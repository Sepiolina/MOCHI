import type { Catalogue } from "../types";
import type { exportVersion as enExportVersion } from "../en/exportVersion";
// 导出为 ZIP 或 tar（owner request 2026-12-10）
export const exportVersion = {
  "exportVersion.menu": "导出为 ZIP 或 tar…",
  "exportVersion.tip": "将此版本或所选条目写入 ZIP 或 tar 文件，供没有 MOCHI 的人使用",
  "exportVersion.heading": "导出为 ZIP 或 tar",
  "exportVersion.what": "导出内容",
  "exportVersion.whole": "整个版本 {seq}",
  "exportVersion.selectedOne": "所选条目",
  "exportVersion.selectedMany": "所选的 {n} 个条目",
  "exportVersion.level": "压缩级别",
  "exportVersion.file": "新文件",
  "exportVersion.noFile": "尚未选择",
  "exportVersion.saveAs": "另存为…",
  "exportVersion.how": "条目先解压到临时文件夹，在那里逐个检查文件，再写入新文件；之后删除该文件夹。已有的文件绝不会被替换。",
  "exportVersion.notEncrypted": "此压缩包已加密，但新文件不会加密：拿到它的人都能读取其中的文件和文件名。",
  "exportVersion.ok": "导出",
  "exportVersion.cancel": "取消",
  "exportVersion.close": "关闭",
  "exportVersion.again": "再次导出",
  "exportVersion.extracting": "正在解压并检查文件…",
  "exportVersion.writing": "正在写入 {name}…",
  "exportVersion.cancelling": "正在取消…",
  "exportVersion.cancelled": "已取消。未写入任何内容。",
  "exportVersion.failed": "无法导出",
  "exportVersion.chooseFailed": "无法选择新文件",
} satisfies Catalogue<typeof enExportVersion>;
