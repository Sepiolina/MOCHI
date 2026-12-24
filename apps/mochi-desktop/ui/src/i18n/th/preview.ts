import type { Catalogue } from "../types";
import type { preview as enPreview } from "../en/preview";
// Looking at a file inside an archive without extracting it.
export const preview = {
  "preview.failed": "แสดงไฟล์นี้ไม่สำเร็จ",
  "preview.badImage": "แสดงรูปภาพนี้ไม่ได้ แตกไฟล์ออกมาเพื่อเปิดในแอปอื่น",
  "preview.imageOf": "รูปภาพ {name}",
  "preview.textOf": "เนื้อหาของ {name}",
  "preview.dimensions": "{width} × {height} พิกเซล",
  "preview.empty": "ไฟล์นี้ว่างเปล่า",
  "preview.truncated": "แสดงเฉพาะส่วนต้นของไฟล์นี้ แตกไฟล์ออกมาเพื่อดูส่วนที่เหลือ",
  "preview.lossy": "อักขระบางตัวอ่านไม่ได้และแสดงเป็น �",
  "preview.tooLarge": "ไฟล์นี้ใหญ่เกินกว่าจะแสดงตัวอย่างได้ แตกไฟล์ออกมาเพื่อเปิด",
  "preview.unsupported": "MOCHI แสดงตัวอย่างข้อความและรูปภาพ PNG, JPEG, GIF, BMP และ WebP ได้ แตกไฟล์นี้ออกมาเพื่อเปิดในแอปอื่น",
  "preview.modeLabel": "แสดงแบบ",
  "preview.modeRendered": "จัดรูปแบบ",
  "preview.modeCode": "โค้ด",
  "preview.inert": "ลิงก์และรูปภาพแสดงเป็นข้อความเท่านั้น ไม่มีการเปิดหรือโหลดสิ่งใดในไฟล์นี้",
  "preview.picture": "[รูปภาพ]",
  "preview.pictureOf": "[รูปภาพ: {name}]",
  "preview.taskDone": "เสร็จแล้ว",
  "preview.taskOpen": "ยังไม่เสร็จ",
} satisfies Catalogue<typeof enPreview>;
