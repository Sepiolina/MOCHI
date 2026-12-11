import type { Catalogue } from "../types";
import type { exportVersion as enExportVersion } from "../en/exportVersion";
// ส่งออกเป็น ZIP หรือ tar (owner request 2026-12-10)
export const exportVersion = {
  "exportVersion.menu": "ส่งออกเป็น ZIP หรือ tar…",
  "exportVersion.tip": "เขียนเวอร์ชันนี้ หรือรายการที่เลือก เป็นไฟล์ ZIP หรือ tar สำหรับผู้ที่ไม่มี MOCHI",
  "exportVersion.heading": "ส่งออกเป็น ZIP หรือ tar",
  "exportVersion.what": "สิ่งที่จะส่งออก",
  "exportVersion.whole": "ทั้งเวอร์ชัน {seq}",
  "exportVersion.selectedOne": "รายการที่เลือก",
  "exportVersion.selectedMany": "รายการที่เลือก {n} รายการ",
  "exportVersion.level": "ระดับการบีบอัด",
  "exportVersion.file": "ไฟล์ใหม่",
  "exportVersion.noFile": "ยังไม่ได้เลือก",
  "exportVersion.saveAs": "บันทึกเป็น…",
  "exportVersion.how": "รายการจะถูกแตกไฟล์ไปยังโฟลเดอร์ชั่วคราว ซึ่งแต่ละไฟล์จะถูกตรวจสอบ แล้วจึงเขียนลงไฟล์ใหม่ จากนั้นโฟลเดอร์จะถูกลบ ไฟล์ที่มีอยู่แล้วจะไม่ถูกแทนที่",
  "exportVersion.notEncrypted": "ไฟล์บีบอัดนี้เข้ารหัสไว้ แต่ไฟล์ใหม่จะไม่ถูกเข้ารหัส ผู้ที่มีไฟล์นี้จะอ่านไฟล์และชื่อไฟล์ได้",
  "exportVersion.ok": "ส่งออก",
  "exportVersion.cancel": "ยกเลิก",
  "exportVersion.close": "ปิด",
  "exportVersion.again": "ส่งออกอีกครั้ง",
  "exportVersion.extracting": "กำลังแตกไฟล์และตรวจสอบ…",
  "exportVersion.writing": "กำลังเขียน {name}…",
  "exportVersion.cancelling": "กำลังยกเลิก…",
  "exportVersion.cancelled": "ยกเลิกแล้ว ไม่มีการเขียนไฟล์ใด",
  "exportVersion.failed": "ส่งออกไม่ได้",
  "exportVersion.chooseFailed": "เลือกไฟล์ใหม่ไม่ได้",
} satisfies Catalogue<typeof enExportVersion>;
