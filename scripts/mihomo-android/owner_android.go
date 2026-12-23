//go:build android && cmfa

package process

// Caral 为安卓内核补上的一个文件（编译时加入，不改动 mihomo 源码，见 scripts/build-mihomo-android.sh）。
// 与 mihomo 一样以 GPL-3.0 发布。
//
// 安卓不允许普通程序查询一条连接属于哪个应用，只有正在运行的 VPN 应用能问系统。
// 内核因此向 Caral（同一个 UID，工作目录下的 owner.sock）询问，Caral 一侧见 OwnerServer.kt。
// 一问一答，每行一条：`tcp 源地址 目标地址` → 包名，查不到时为空行。
// 问不到时按「未知应用」处理，不影响联网。

import (
	"bufio"
	"fmt"
	"net"
	"strings"
	"time"

	C "github.com/metacubex/mihomo/constant"
)

// 每条新连接都要等这个结果，Caral 没有响应时最多耽误这么久
const ownerTimeout = 300 * time.Millisecond

type ownerConn struct {
	net.Conn
	r *bufio.Reader
}

// 空闲的询问通道，避免每条连接都重新建立
var ownerIdle = make(chan *ownerConn, 8)

func init() { DefaultPackageNameResolver = askOwner }

func askOwner(m *C.Metadata) (string, error) {
	if m.Type != C.TUN || m.RawSrcAddr == nil || m.RawDstAddr == nil {
		return "", ErrNotFound
	}
	pkg, err := ownerQuery(fmt.Sprintf("%s %s %s\n", m.NetWork, m.RawSrcAddr, m.RawDstAddr))
	if err == nil && pkg == "" {
		err = ErrNotFound
	}
	return pkg, err
}

func ownerQuery(q string) (string, error) {
	deadline := time.Now().Add(ownerTimeout)
	for {
		var c *ownerConn
		reused := true
		select {
		case c = <-ownerIdle:
		default:
			n, err := net.DialTimeout("unix", C.Path.HomeDir()+"/owner.sock", time.Until(deadline))
			if err != nil {
				return "", err
			}
			c, reused = &ownerConn{n, bufio.NewReader(n)}, false
		}
		_ = c.SetDeadline(deadline)
		_, err := c.Write([]byte(q))
		var line string
		if err == nil {
			line, err = c.r.ReadString('\n')
		}
		if err != nil {
			_ = c.Close()
			// 空闲通道可能已被对方关闭，换一条再问；超时则放弃
			if reused && time.Now().Before(deadline) {
				continue
			}
			return "", err
		}
		select {
		case ownerIdle <- c:
		default:
			_ = c.Close()
		}
		return strings.TrimSpace(line), nil
	}
}
