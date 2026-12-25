/** The items in the order the user saved. Items the saved order does not know,
 *  such as ones added in a newer version, stay behind their usual neighbour. */
export function inOrder<T extends { id: string }>(items: T[], saved: string[]): T[] {
  const result = [...new Set(saved)].flatMap((id) => items.find((item) => item.id === id) ?? []);
  items.forEach((item, i) => {
    if (result.includes(item)) return;
    const before = i === 0 ? -1 : result.indexOf(items[i - 1]);
    result.splice(before + 1, 0, item);
  });
  return result;
}

/** The ids with one of them moved next to another. */
export function moveNextTo(
  ids: string[],
  id: string,
  target: string,
  place: "before" | "after",
): string[] {
  if (id === target) return ids;
  const rest = ids.filter((other) => other !== id);
  rest.splice(rest.indexOf(target) + (place === "after" ? 1 : 0), 0, id);
  return rest;
}
