import type { Catalogue } from "../types";
import type { preview as enPreview } from "../en/preview";
// Looking at a file inside an archive without extracting it.
export const preview = {
  "preview.failed": "无法显示此文件",
  "preview.badImage": "无法显示此图片。请解压后用其他应用打开。",
  "preview.imageOf": "图片 {name}",
  "preview.textOf": "{name} 的内容",
  "preview.dimensions": "{width} × {height} 像素",
  "preview.empty": "此文件为空。",
  "preview.truncated": "仅显示此文件的开头部分。解压后可查看其余内容。",
  "preview.lossy": "部分字符无法读取，显示为 �。",
  "preview.tooLarge": "此文件太大，无法预览。请解压后打开。",
  "preview.unsupported": "MOCHI 可以预览文本以及 PNG、JPEG、GIF、BMP 和 WebP 图片。请解压此文件后用其他应用打开。",
  "preview.modeLabel": "显示方式",
  "preview.modeRendered": "渲染视图",
  "preview.modeCode": "代码",
  "preview.inert": "链接和图片仅显示为文字。不会打开或加载此文件中的任何内容。",
  "preview.picture": "[图片]",
  "preview.pictureOf": "[图片：{name}]",
  "preview.taskDone": "已完成",
  "preview.taskOpen": "未完成",
} satisfies Catalogue<typeof enPreview>;
