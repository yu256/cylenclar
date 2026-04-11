import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CheckIcon } from "lucide-react";

import { currencies, type CurrencyInfo } from "@/shared/lib/currency";
import { cn, normalizeSearchText } from "@/shared/lib/utils";

type CurrencyComboboxProps = {
  value: string;
  onValueChange: (value: string) => void;
  id?: string;
};

export function CurrencyCombobox({ value, onValueChange, id }: CurrencyComboboxProps) {
  const [inputValue, setInputValue] = useState(value);
  const [open, setOpen] = useState(false);
  const [highlightIndex, setHighlightIndex] = useState(0);
  const containerRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setInputValue(value);
  }, [value]);

  const filtered = useMemo(() => {
    if (!inputValue) return currencies;
    const query = normalizeSearchText(inputValue);
    return currencies.filter(
      (c) => c.code.toLowerCase().includes(query) || normalizeSearchText(c.label).includes(query),
    );
  }, [inputValue]);

  const select = useCallback(
    (currency: CurrencyInfo) => {
      onValueChange(currency.code);
      setInputValue(currency.code);
      setOpen(false);
    },
    [onValueChange],
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (!open) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          setOpen(true);
          e.preventDefault();
        }
        return;
      }
      switch (e.key) {
        case "ArrowDown":
          e.preventDefault();
          setHighlightIndex((i) => Math.min(i + 1, filtered.length - 1));
          break;
        case "ArrowUp":
          e.preventDefault();
          setHighlightIndex((i) => Math.max(i - 1, 0));
          break;
        case "Enter":
          e.preventDefault();
          if (filtered[highlightIndex]) {
            select(filtered[highlightIndex]);
          }
          break;
        case "Escape":
          e.preventDefault();
          setOpen(false);
          setInputValue(value);
          break;
      }
    },
    [open, filtered, highlightIndex, select, value],
  );

  useEffect(() => {
    const item = listRef.current?.children[highlightIndex] as HTMLElement | undefined;
    item?.scrollIntoView({ block: "nearest" });
  }, [highlightIndex]);

  useEffect(() => {
    function handleClickOutside(e: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
        setInputValue(value);
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, [value]);

  return (
    <div ref={containerRef} className="relative">
      <input
        id={id}
        type="text"
        role="combobox"
        aria-expanded={open}
        aria-autocomplete="list"
        aria-controls={id ? `${id}-listbox` : undefined}
        autoComplete="off"
        data-slot="input"
        className="h-8 w-full min-w-0 rounded-lg border border-input bg-transparent px-2.5 py-1 text-base transition-colors outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 md:text-sm"
        value={inputValue}
        placeholder="JPY"
        onChange={(e) => {
          const v = e.target.value.toUpperCase();
          setInputValue(v);
          setOpen(true);
          setHighlightIndex(0);
        }}
        onFocus={() => setOpen(true)}
        onKeyDown={handleKeyDown}
      />
      {open && filtered.length > 0 && (
        <div
          id={id ? `${id}-listbox` : undefined}
          role="listbox"
          ref={listRef}
          className="absolute top-full left-0 z-50 mt-1 max-h-60 w-full overflow-auto rounded-2xl border border-border/70 bg-popover p-1 shadow-xl"
        >
          {filtered.map((c, i) => (
            <div
              key={c.code}
              role="option"
              aria-selected={c.code === value}
              className={cn(
                "relative flex w-full cursor-default items-center rounded-xl py-2 pl-3 pr-8 text-sm select-none",
                i === highlightIndex && "bg-accent text-accent-foreground",
              )}
              onMouseEnter={() => setHighlightIndex(i)}
              onMouseDown={(e) => {
                e.preventDefault();
                select(c);
              }}
            >
              {c.code === value && (
                <span className="pointer-events-none absolute right-2 flex size-4 items-center justify-center">
                  <CheckIcon className="size-4" />
                </span>
              )}
              {c.code} – {c.label}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
