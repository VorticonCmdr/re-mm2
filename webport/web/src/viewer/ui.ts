import { createElement, type IconNode } from "lucide";

export const $ = <T extends HTMLElement = HTMLElement>(
  selector: string,
  parent: ParentNode = document,
) => parent.querySelector<T>(selector)!;
export function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}
export function icon(shape: IconNode, size = 18) {
  const node = createElement(shape);
  node.setAttribute("width", String(size));
  node.setAttribute("height", String(size));
  node.setAttribute("stroke-width", "1.85");
  node.setAttribute("aria-hidden", "true");
  return node;
}
export function btn(label: string, shape: IconNode, fn: () => void, text = "") {
  const b = el("button", "", text);
  b.title = label;
  b.setAttribute("aria-label", label);
  b.prepend(icon(shape));
  b.onclick = fn;
  return b;
}
export function download(name: string, data: Blob) {
  const a = el("a");
  a.href = URL.createObjectURL(data);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}
export function options(items: string[], label: string, change: (v: string) => void) {
  const s = el("select");
  s.setAttribute("aria-label", label);
  for (const name of items) s.add(new Option(name, name));
  s.onchange = () => change(s.value);
  return s;
}
export const hex = (c: number) => c.toString(16).padStart(2, "0").toUpperCase();
