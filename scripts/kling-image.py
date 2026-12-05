#!/usr/bin/env python3
"""
Caral 本地生图工具（Kling AI 国际版开放平台 API，纯 Python 3 标准库，零依赖）。

默认读取项目根目录 `tmp/kling.env`（已加入 .gitignore，权限 600）中的 `KLING_API_KEY`，
调用 Kling Image 4.0（POST /image-generation/kling-4.0 + GET /tasks?task_ids=...），
并将生成结果保存到 `tmp/icon-candidates/`（仅预览，绝不自动替换 App 图标）。
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import hmac
import json
import mimetypes
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_ENV = REPO_ROOT / "tmp" / "kling.env"
DEFAULT_OUT = REPO_ROOT / "tmp" / "icon-candidates"


def load_env(env_path: Path) -> dict[str, str]:
    values: dict[str, str] = {}
    if env_path.exists():
        for raw in env_path.read_text(encoding="utf-8").splitlines():
            line = raw.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            k = k.strip()
            v = v.strip().strip('"').strip("'")
            if k:
                values[k] = v
    for k in (
        "KLING_API_KEY",
        "KLING_ACCESS_KEY",
        "KLING_SECRET_KEY",
        "KLING_BASE_URL",
        "KLING_ENDPOINT",
        "KLING_MODEL",
        "KLING_RESOLUTION",
    ):
        if os.environ.get(k):
            values[k] = os.environ[k]
    return values


def _b64url(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def make_jwt(access_key: str, secret_key: str, ttl_seconds: int = 1800) -> str:
    now = int(time.time())
    header = {"alg": "HS256", "typ": "JWT"}
    payload = {"iss": access_key, "exp": now + ttl_seconds, "nbf": now - 5}
    signing_input = (
        f"{_b64url(json.dumps(header, separators=(',', ':')).encode())}."
        f"{_b64url(json.dumps(payload, separators=(',', ':')).encode())}"
    )
    sig = hmac.new(secret_key.encode("utf-8"), signing_input.encode("ascii"), hashlib.sha256).digest()
    return f"{signing_input}.{_b64url(sig)}"


def resolve_bearer(cfg: dict[str, str]) -> tuple[str | None, str]:
    api_key = cfg.get("KLING_API_KEY", "").strip()
    if api_key:
        return api_key, "API Key (Bearer)"
    ak = cfg.get("KLING_ACCESS_KEY", "").strip()
    sk = cfg.get("KLING_SECRET_KEY", "").strip()
    if ak and sk:
        return make_jwt(ak, sk), "AK/SK (JWT)"
    return None, "未配置"


def encode_image(path: Path, data_uri: bool) -> str:
    if not path.exists():
        raise FileNotFoundError(f"参考图不存在: {path}")
    raw_b64 = base64.b64encode(path.read_bytes()).decode("ascii")
    if not data_uri:
        return raw_b64
    mime, _ = mimetypes.guess_type(str(path))
    mime = mime or "image/jpeg"
    return f"data:{mime};base64,{raw_b64}"


def http_json(method: str, url: str, token: str, payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = json.dumps(payload, ensure_ascii=False).encode("utf-8") if payload is not None else None
    req = urllib.request.Request(
        url,
        data=body,
        method=method,
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
            "Accept": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=90) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        err_body = e.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"HTTP {e.code} {e.reason}: {err_body}") from None
    except urllib.error.URLError as e:
        raise RuntimeError(f"网络请求失败: {e.reason}") from None


def download_file(url: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["curl", "-sSL", "--max-time", "60", "-o", str(dest), url], check=True)


def extract_image_urls(obj: Any) -> list[str]:
    urls: list[str] = []

    def walk(node: Any) -> None:
        if isinstance(node, dict):
            for k, v in node.items():
                if k in ("url", "image_url") and isinstance(v, str) and v.startswith("http"):
                    if v not in urls:
                        urls.append(v)
                else:
                    walk(v)
        elif isinstance(node, list):
            for item in node:
                walk(item)

    walk(obj)
    return urls


def build_v4_payload(
    prompt: str,
    refs: list[Path],
    resolution: str,
    aspect_ratio: str,
    n: int,
    use_data_uri: bool = True,
) -> dict[str, Any]:
    contents: list[dict[str, Any]] = [{"type": "prompt", "text": prompt}]
    for idx, ref_path in enumerate(refs, start=1):
        contents.append(
            {
                "type": "refer_image",
                "id": f"img{idx}",
                "url": encode_image(ref_path, data_uri=use_data_uri),
            }
        )
    return {
        "contents": contents,
        "settings": {
            "result_type": "single",
            "image_count": n,
            "aspect_ratio": aspect_ratio,
            "resolution": resolution,
        },
    }


def build_legacy_payload(
    endpoint: str,
    model: str,
    prompt: str,
    refs: list[Path],
    resolution: str,
    aspect_ratio: str,
    n: int,
) -> dict[str, Any]:
    mapped_prompt = prompt.replace("@img1", "<<<image_1>>>").replace("@img2", "<<<image_2>>>")
    if "omni-image" in endpoint:
        body: dict[str, Any] = {
            "model_name": model,
            "prompt": mapped_prompt,
            "resolution": resolution,
            "aspect_ratio": aspect_ratio,
            "n": n,
            "result_type": "single",
        }
        if refs:
            body["image_list"] = [{"image": encode_image(p, data_uri=False)} for p in refs]
        return body

    body = {
        "model_name": model,
        "prompt": mapped_prompt,
        "resolution": resolution,
        "aspect_ratio": aspect_ratio,
        "n": n,
    }
    if refs:
        body["image"] = encode_image(refs[0], data_uri=False)
        body["image_fidelity"] = 0.55
    return body


def run_generation(args: argparse.Namespace) -> int:
    cfg = load_env(Path(args.env))
    token, auth_mode = resolve_bearer(cfg)
    base_url = (args.base_url or cfg.get("KLING_BASE_URL") or "https://api-singapore.klingai.com").rstrip("/")
    endpoint = args.endpoint or "/image-generation/kling-4.0"
    if not endpoint.startswith("/"):
        endpoint = "/" + endpoint
    model = args.model or cfg.get("KLING_MODEL") or "kling-4.0"
    resolution = args.resolution or cfg.get("KLING_RESOLUTION") or "2k"
    is_v4 = "/image-generation/" in endpoint

    if args.check:
        print(f"配置文件: {args.env}")
        print(f"鉴权状态: {'已配置 - ' + auth_mode if token else '未填写'}")
        print(f"端点: {base_url}{endpoint}")
        print(f"默认分辨率: {resolution}")
        return 0 if token else 1

    if not token:
        print(f"错误: 尚未填写 KLING_API_KEY。请在 {args.env} 中填入你的 API Key。", file=sys.stderr)
        return 1

    if not args.prompt:
        print("错误: 请通过 --prompt 提供生图提示词。", file=sys.stderr)
        return 1

    refs = [Path(r) for r in (args.ref or [])]
    prefix = args.name or "kling4"

    if is_v4:
        payload = build_v4_payload(
            args.prompt, refs, resolution, args.aspect_ratio, args.n, use_data_uri=not args.raw_base64
        )
    else:
        payload = build_legacy_payload(endpoint, model, args.prompt, refs, resolution, args.aspect_ratio, args.n)

    submit_url = f"{base_url}{endpoint}"
    print(f"==> 提交生图任务: {submit_url} (auth={auth_mode}, resolution={resolution}, n={args.n}, refs={len(refs)})")
    resp = http_json("POST", submit_url, token, payload)
    code = resp.get("code")
    if code not in (0, None):
        print(f"提交失败 (code={code}): {resp.get('message') or json.dumps(resp, ensure_ascii=False)}", file=sys.stderr)
        return 2

    data = resp.get("data") or {}
    task_id = data.get("id") or data.get("task_id")
    if not task_id:
        print(f"未返回任务 ID: {json.dumps(resp, ensure_ascii=False)}", file=sys.stderr)
        return 2

    print(f"任务已创建: task_id={task_id}，开始轮询状态...")
    poll_url = (
        f"{base_url}/tasks?task_ids={urllib.parse.quote(str(task_id))}" if is_v4 else f"{submit_url}/{task_id}"
    )

    deadline = time.time() + args.timeout
    while time.time() < deadline:
        time.sleep(3)
        poll_token, _ = resolve_bearer(cfg)
        status_resp = http_json("GET", poll_url, poll_token or token)
        if status_resp.get("code") not in (0, None):
            print(f"查询失败: {json.dumps(status_resp, ensure_ascii=False)}", file=sys.stderr)
            return 3

        sdata = status_resp.get("data")
        if isinstance(sdata, list) and sdata:
            task_obj = sdata[0]
        elif isinstance(sdata, dict):
            if isinstance(sdata.get("tasks"), list) and sdata["tasks"]:
                task_obj = sdata["tasks"][0]
            elif isinstance(sdata.get("items"), list) and sdata["items"]:
                task_obj = sdata["items"][0]
            else:
                task_obj = sdata
        else:
            task_obj = {}

        st = str(task_obj.get("status") or task_obj.get("task_status") or "unknown").lower()
        print(f"  状态: {st}")
        if st in ("succeeded", "succeed", "completed", "success"):
            urls = extract_image_urls(task_obj)
            if not urls:
                print(f"任务已完成但未解析到图片 URL: {json.dumps(task_obj, ensure_ascii=False)}", file=sys.stderr)
                return 4
            out_dir = Path(args.out)
            ts = int(time.time())
            saved: list[Path] = []
            for idx, img_url in enumerate(urls, start=1):
                ext = ".png" if ".png" in img_url.lower() else ".jpg"
                dest = out_dir / f"{prefix}_{ts}_{idx}{ext}"
                download_file(img_url, dest)
                saved.append(dest)
                print(f"已保存: {dest}")
            return 0 if saved else 4
        if st in ("failed", "error", "cancelled", "canceled"):
            print(f"生成失败: {json.dumps(task_obj, ensure_ascii=False)}", file=sys.stderr)
            return 3

    print(f"轮询超时（task_id={task_id}），可稍后手动查询。", file=sys.stderr)
    return 5


def main() -> int:
    parser = argparse.ArgumentParser(description="Kling AI 国际版生图 CLI（默认 Kling Image 4.0）")
    parser.add_argument("--env", default=str(DEFAULT_ENV), help="密钥配置文件路径（默认 tmp/kling.env）")
    parser.add_argument("--check", action="store_true", help="仅检查配置状态，不消耗额度")
    parser.add_argument("--prompt", help="生图提示词（多图参考时用 @img1 / @img2 引用 --ref）")
    parser.add_argument("--ref", action="append", help="参考图本地路径，可重复传入多个")
    parser.add_argument("--endpoint", help="接口路径，默认 /image-generation/kling-4.0")
    parser.add_argument("--model", help="模型名（仅切换旧版 /v1/images/* 接口时生效）")
    parser.add_argument("--base-url", help="覆盖国际版 API 域名（默认 https://api-singapore.klingai.com）")
    parser.add_argument("--resolution", choices=["1k", "2k", "4k"], help="输出分辨率（默认 2k）")
    parser.add_argument("--aspect-ratio", default="1:1", help="宽高比（默认 1:1）")
    parser.add_argument("--n", type=int, default=1, help="生成张数（默认 1）")
    parser.add_argument("--raw-base64", action="store_true", help="参考图使用裸 Base64（不带 data:image/... 前缀）")
    parser.add_argument("--name", help="输出文件名前缀")
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="输出目录（默认 tmp/icon-candidates）")
    parser.add_argument("--timeout", type=int, default=240, help="轮询超时秒数")
    args = parser.parse_args()
    return run_generation(args)


if __name__ == "__main__":
    raise SystemExit(main())
