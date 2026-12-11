import type { TFunction } from '../i18n';

/** English names of the 18 starter categories, by their fixed id. They must
 *  match STARTER_CATEGORIES in src-tauri/src/db/schema.rs (a test checks). */
export const STARTER_NAMES: Readonly<Record<number, string>> = {
  1: 'Development',
  2: 'Design',
  3: 'Writing',
  4: 'Research',
  5: 'Learning',
  6: 'Communication',
  7: 'Social',
  8: 'Browsing',
  9: 'Video',
  10: 'Entertainment',
  11: 'Games',
  12: 'Utilities',
  13: 'System',
  14: 'Finance',
  15: 'Office',
  16: 'Health',
  17: 'Shopping',
  18: 'Idle',
};

/** Display name of a category.
 *  - Unmatched activity (no id) gets the translated "Uncategorized" (the
 *    backend sends the English word).
 *  - A starter category still carrying its original English name is shown
 *    in the UI language (`category.starter.<id>`).
 *  - A category the user created or renamed shows its own name. */
export function categoryName(c: { category_id: number | null; name: string }, t: TFunction): string {
  if (c.category_id === null) return t('category.uncategorized');
  if (STARTER_NAMES[c.category_id] === c.name) return t(`category.starter.${c.category_id}`);
  return c.name;
}

/** Same for a row of list_categories (`id` instead of `category_id`). */
export function catName(c: { id: number; name: string }, t: TFunction): string {
  return categoryName({ category_id: c.id, name: c.name }, t);
}

/** Only #rrggbb from the database is used as a colour; anything else falls
 *  back to a neutral token. */
export function safeColor(color: string | null | undefined): string {
  return color && /^#[0-9a-fA-F]{6}$/.test(color) ? color : 'var(--cat-8)';
}
