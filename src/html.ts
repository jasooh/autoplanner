// Pages are written as HTML. Whatever is put into them is text unless it was
// itself written with `html`, so a course can't slip in markup of its own.

export class Html {
  readonly text: string;
  constructor(text: string) {
    this.text = text;
  }
}
type Part = Html | string | number | boolean | null | undefined | Part[];

export const escape = (text: string) => text.replace(/[&<>"'`]/g, (c) => `&#${c.charCodeAt(0)};`);
const one = (part: Part): string =>
  part instanceof Html
    ? part.text
    : Array.isArray(part)
      ? part.map(one).join("")
      : part === null || part === undefined || typeof part === "boolean"
        ? ""
        : escape(String(part));

export const html = (strings: TemplateStringsArray, ...parts: Part[]) =>
  new Html(
    strings.reduce((all, s, n) => {
      const part = parts[n - 1];
      // Only these say "false". Everything else that doesn't hold is left out.
      return all + (typeof part === "boolean" && /\saria-[a-z]+="$/.test(strings[n - 1]) ? String(part) : one(part)) + s;
    }),
  );

/** Puts a page in place. Its styles are set one by one, because the window
 * doesn't allow any inside HTML. */
export function put(node: Element, page: Html) {
  node.innerHTML = page.text;
  for (const styled of node.querySelectorAll<HTMLElement>("[data-css]")) {
    styled.style.cssText = styled.dataset.css!;
    delete styled.dataset.css;
  }
}
