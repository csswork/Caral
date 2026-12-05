# AGENTS.md — Caral 协作与工具使用说明

## 图标与视觉资产规范

- **先审核再替换**：新生成的 App 图标或视觉素材必须先输出到 `tmp/`（已在 `.gitignore` 中忽略）供用户预览审核，**未经用户明确批准，不得替换 `apps/macos/Assets/AppIcon.icns`、`AppIcon.png` 或应用源码中的品牌组件**。
- **候选预览目录**：`tmp/icon-candidates/` 存放当前保留的所有候选图标原图与精修图。

---

## 本地生图工具：`scripts/kling-image.py`（Kling AI 国际版开放平台 API）

本项目内置了零第三方依赖的 Python 3 脚本 `scripts/kling-image.py`，用于直接使用用户的 **Kling AI 国际版 API 资源包** 生图（默认调用最新 **Kling Image 4.0**）。

### 1. 密钥配置（严禁泄露与提交）

- 配置文件位于：`tmp/kling.env`（目录 `/tmp` 已在 `.gitignore` 中忽略，文件权限保持 `600`）。
- **安全红线**：严禁在终端日志、聊天记录或 Git 提交中打印或写入 `KLING_API_KEY`（也支持环境变量同名注入）。
- `tmp/kling.env` 示例结构：
  ```env
  KLING_API_KEY=<your-api-key>
  KLING_BASE_URL=https://api-singapore.klingai.com
  KLING_RESOLUTION=2k
  ```
- 配置自检（不消耗任何额度、不打印密钥）：
  ```bash
  python3 scripts/kling-image.py --check
  ```

### 2. 常用命令

#### Kling Image 4.0 文生图（默认接口 `/image-generation/kling-4.0`）
```bash
python3 scripts/kling-image.py \
  --prompt "Modern minimalist macOS squircle app icon ..." \
  --resolution 2k \
  --aspect-ratio 1:1 \
  --name caral_v4 \
  --out tmp/icon-candidates
```

#### Kling Image 4.0 多参考图精修（通过 `@img1` / `@img2` 引用 `--ref`）
```bash
python3 scripts/kling-image.py \
  --ref tmp/icon-candidates/option-e-original.jpg \
  --ref tmp/icon-candidates/kling4-option-e-rounded.png \
  --prompt "Based on @img1 and @img2, make the rounded frosted cat icon even simpler and gentler..." \
  --resolution 2k \
  --aspect-ratio 1:1 \
  --name kling4_e_next \
  --out tmp/icon-candidates
```

#### 切换到旧版 Omni / Standard 接口（可选）
```bash
python3 scripts/kling-image.py \
  --endpoint /v1/images/omni-image \
  --model kling-v3-omni \
  --ref tmp/icon-candidates/option-e-original.jpg \
  --prompt "Based on <<<image_1>>> ..." \
  --resolution 2k
```

### 3. 协议细节备忘

- **鉴权方式**：新版开放平台单串 Key（`api-key-kling-...`）直接以 `Authorization: Bearer <KLING_API_KEY>` 传入；脚本同时向下兼容旧版 `KLING_ACCESS_KEY` + `KLING_SECRET_KEY` 签发 HS256 JWT。
- **Kling Image 4.0 接口**：
  - 提交任务：`POST https://api-singapore.klingai.com/image-generation/kling-4.0`
  - 参考图格式：`contents` 数组中使用 `{"type": "refer_image", "id": "img1", "url": "data:image/...;base64,..."}`，在 `prompt` 中以 `@img1` 引用。
  - 轮询任务：`GET https://api-singapore.klingai.com/tasks?task_ids=<id>`，终态为 `succeeded` / `failed`。
- **结果下载**：脚本使用 `curl -sSL` 下载返回的高清原图并保存至 `tmp/icon-candidates/`。
