/**
 * cn() — gộp lớp utility theo quy ước shadcn/ui: `clsx` (điều kiện) + `tailwind-merge` (lớp sau thắng).
 *
 * Vì sao cần: component mới dùng utility của Tailwind, và khi ghép lớp từ ngoài vào (`className`)
 * thì lớp sau phải thắng lớp trước — nếu không sẽ phải dùng `!important` (dấu hiệu thiết kế sai).
 */
import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
