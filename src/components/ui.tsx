import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { Check, ChevronDown, X } from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { tr, tx } from "../lib/i18n";

export const spring = { type: "spring", stiffness: 520, damping: 38, mass: 0.8 } as const;
export const softSpring = { type: "spring", stiffness: 260, damping: 30 } as const;

// ------------------------------------------------------------------ buttons

type BtnProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "ghost" | "outline" | "danger";
  size?: "sm" | "md";
  icon?: ReactNode;
};

export function Button({ variant = "outline", size = "md", icon, className, children, ...rest }: BtnProps) {
  return (
    <button
      {...rest}
      className={clsx(
        "inline-flex items-center justify-center gap-1.5 rounded-lg font-medium whitespace-nowrap select-none",
        "transition-[background,border-color,color,transform,box-shadow] duration-150 active:scale-[0.97] disabled:opacity-45 disabled:pointer-events-none",
        size === "sm" ? "h-7 px-2.5 text-xs" : "h-8.5 px-3.5 text-sm",
        variant === "primary" && "bg-accent text-accent-ink hover:brightness-110 shadow-[0_1px_0_rgb(255_255_255/0.25)_inset]",
        variant === "outline" && "border border-line bg-surface text-text hover:bg-hover",
        variant === "ghost" && "text-muted hover:text-text hover:bg-hover",
        variant === "danger" && "border border-line text-p1 hover:bg-[color-mix(in_oklab,var(--p1)_12%,transparent)]",
        className,
      )}
    >
      {icon}
      {children}
    </button>
  );
}

export function IconButton({ className, children, label, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      {...rest}
      aria-label={label}
      data-tip={label}
      className={clsx(
        "inline-grid place-items-center size-7 rounded-md text-muted hover:text-text hover:bg-hover transition-colors active:scale-95",
        className,
      )}
    >
      {children}
    </button>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="inline-flex h-5 min-w-5 items-center justify-center rounded border border-line bg-raised px-1 font-mono text-[10.5px] text-muted">
      {children}
    </kbd>
  );
}

// ------------------------------------------------------------------ chips & bars

export function Dot({ color, pulse }: { color: string; pulse?: boolean }) {
  return (
    <span className="relative inline-flex size-2 shrink-0">
      {pulse && <span className="absolute inset-0 rounded-full animate-ping opacity-60" style={{ background: color }} />}
      <span className="relative size-2 rounded-full" style={{ background: color }} />
    </span>
  );
}

export function Chip({ color, children, className }: { color?: string; children: ReactNode; className?: string }) {
  return (
    <span
      className={clsx("inline-flex items-center gap-1.5 rounded-md px-1.5 py-0.5 text-xs font-medium whitespace-nowrap", className)}
      style={{
        color: color ?? "var(--muted)",
        background: `color-mix(in oklab, ${color ?? "var(--muted)"} 13%, transparent)`,
      }}
    >
      {children}
    </span>
  );
}

export function Bar({ value, color = "var(--accent)", className, delay = 0 }: { value: number; color?: string; className?: string; delay?: number }) {
  return (
    <div className={clsx("h-1.5 rounded-full bg-track overflow-hidden", className)}>
      <motion.div
        className="h-full rounded-full"
        style={{ background: color }}
        initial={{ width: 0 }}
        animate={{ width: `${Math.max(0, Math.min(100, value))}%` }}
        transition={{ ...softSpring, delay }}
      />
    </div>
  );
}

// ------------------------------------------------------------------ segmented control

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  size = "md",
  full,
  wrap,
}: {
  value: T;
  options: { value: T; label: ReactNode; icon?: ReactNode }[];
  onChange: (v: T) => void;
  size?: "sm" | "md";
  /** Stretch to the container width with equal-width options. */
  full?: boolean;
  /** Go on to a second line when the options are wider than the place, as longer languages can be. */
  wrap?: boolean;
}) {
  const id = useId();
  return (
    <div className={clsx("rounded-lg border border-line bg-panel p-0.5", full ? "flex w-full" : "inline-flex", wrap && "flex-wrap justify-self-start")}>
      {options.map((o) => (
        <button
          key={o.value}
          onClick={() => onChange(o.value)}
          className={clsx(
            "relative inline-flex items-center gap-1.5 rounded-md font-medium transition-colors",
            full && "min-w-0 flex-1 justify-center",
            size === "sm" ? "h-6 px-2 text-xs" : "h-7 px-3 text-sm",
            value === o.value ? "text-text" : "text-muted hover:text-text",
          )}
        >
          {value === o.value && (
            <motion.span layoutId={`seg-${id}`} className="absolute inset-0 rounded-md bg-raised shadow-sm border border-line" transition={spring} />
          )}
          <span className="relative inline-flex items-center gap-1.5">
            {o.icon}
            {o.label}
          </span>
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ popover menu

/**
 * While `active`, the Space key runs `confirm` — a quick way to accept a confirmation dialog.
 * Ignored while typing in a field.
 */
export function useSpaceToConfirm(active: boolean, confirm: () => void) {
  useEffect(() => {
    if (!active) return;
    const k = (e: KeyboardEvent) => {
      if (e.code !== "Space" || e.repeat || e.ctrlKey || e.altKey || e.metaKey) return;
      if ((e.target as HTMLElement | null)?.closest?.("input, textarea, select, [contenteditable]")) return;
      e.preventDefault();
      confirm();
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [active, confirm]);
}

/** The "press Space" hint shown in confirmation dialogs. */
export function SpaceHint({ action }: { action: "create" | "delete" }) {
  return (
    <span className="mr-auto flex items-center gap-1.5 text-xs text-faint">
      {tx(action === "delete" ? "Press {key} to delete" : "Press {key} to create", { key: <Kbd>{tr("Space")}</Kbd> })}
    </span>
  );
}

export function useOutside(ref: React.RefObject<HTMLElement | null>, onOut: () => void, active: boolean) {
  useEffect(() => {
    if (!active) return;
    const h = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onOut();
    };
    const k = (e: KeyboardEvent) => e.key === "Escape" && onOut();
    window.addEventListener("mousedown", h);
    window.addEventListener("keydown", k);
    return () => {
      window.removeEventListener("mousedown", h);
      window.removeEventListener("keydown", k);
    };
  }, [ref, onOut, active]);
}

export interface Option {
  value: string;
  label: ReactNode;
  color?: string;
  hint?: ReactNode;
}

/** A compact select rendered as a popover list. */
export function Select({
  value,
  options,
  onChange,
  trigger,
  placeholder = tr("Choose…"),
  align = "left",
  className,
}: {
  value: string;
  options: Option[];
  onChange: (v: string) => void;
  trigger?: ReactNode;
  placeholder?: string;
  align?: "left" | "right";
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ top: 0, left: 0, width: 0 });
  useOutside(
    pop,
    () => setOpen(false),
    open,
  );
  useLayoutEffect(() => {
    if (!open || !btn.current) return;
    const r = btn.current.getBoundingClientRect();
    const h = Math.min(options.length * 32 + 10, 320);
    const top = r.bottom + h + 8 > window.innerHeight ? r.top - h - 6 : r.bottom + 6;
    setPos({ top, left: align === "right" ? r.right : r.left, width: r.width });
  }, [open, align, options.length]);
  const current = options.find((o) => o.value === value);
  return (
    <>
      <button
        ref={btn}
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          setOpen((o) => !o);
        }}
        className={clsx(
          trigger ? "" : "field flex items-center justify-between gap-2 text-left",
          className,
        )}
      >
        {trigger ?? (
          <>
            <span className="flex items-center gap-2 truncate">
              {current?.color && <Dot color={current.color} />}
              {current ? current.label : <span className="text-faint">{placeholder}</span>}
            </span>
            <ChevronDown size={14} className="text-muted shrink-0" />
          </>
        )}
      </button>
      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={pop}
              initial={{ opacity: 0, y: -4, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -4, scale: 0.98, transition: { duration: 0.1 } }}
              transition={spring}
              className="fixed z-[100] max-h-80 overflow-auto rounded-xl border border-line bg-surface p-1 shadow-[var(--shadow-pop)]"
              style={{
                top: pos.top,
                left: align === "right" ? undefined : pos.left,
                right: align === "right" ? window.innerWidth - pos.left : undefined,
                minWidth: Math.max(pos.width, 180),
                transformOrigin: "top",
              }}
              onClick={(e) => e.stopPropagation()}
            >
              {options.map((o) => (
                <button
                  key={o.value}
                  onClick={() => {
                    onChange(o.value);
                    setOpen(false);
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 h-8 text-sm text-left hover:bg-hover"
                >
                  {o.color && <Dot color={o.color} />}
                  <span className="flex-1 truncate">{o.label}</span>
                  {o.hint && <span className="text-xs text-faint">{o.hint}</span>}
                  {o.value === value && <Check size={14} className="text-accent" />}
                </button>
              ))}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}

/** An on/off switch. */export function Switch({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={label}
      onClick={() => onChange(!on)}
      className={clsx("relative h-5 w-9 shrink-0 rounded-full transition-colors duration-200", on ? "bg-ok" : "bg-line")}
    >
      <motion.span className="absolute top-0.5 size-4 rounded-full bg-white shadow" animate={{ left: on ? 18 : 2 }} transition={spring} />
    </button>
  );
}

// ------------------------------------------------------------------ modal & drawer

const LayerCtx = createContext(0);

export function Modal({
  open,
  onClose,
  children,
  width = 520,
  title,
}: {
  open: boolean;
  onClose: () => void;
  children: ReactNode;
  width?: number;
  title?: ReactNode;
}) {
  const depth = useContext(LayerCtx);
  useEffect(() => {
    if (!open) return;
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [open, onClose]);
  return createPortal(
    <AnimatePresence>
      {open && (
        <LayerCtx.Provider value={depth + 1}>
          <motion.div
            className="fixed inset-0 z-[80] grid place-items-start justify-center pt-[12vh]"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.16 }}
          >
            <div className="absolute inset-0 backdrop-blur-[2px]" style={{ background: "var(--scrim)" }} onMouseDown={onClose} />
            <motion.div
              role="dialog"
              aria-modal
              initial={{ opacity: 0, y: 14, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 8, scale: 0.98, transition: { duration: 0.12 } }}
              transition={spring}
              className="relative rounded-2xl border border-line bg-surface shadow-[var(--shadow-pop)]"
              style={{ width }}
            >
              {title && (
                <div className="flex items-center justify-between px-5 pt-4">
                  <h2 className="display text-md font-semibold">{title}</h2>
                  <IconButton label={tr("Close")} onClick={onClose}>
                    <X size={16} />
                  </IconButton>
                </div>
              )}
              {children}
            </motion.div>
          </motion.div>
        </LayerCtx.Provider>
      )}
    </AnimatePresence>,
    document.body,
  );
}

export function Drawer({ open, onClose, children, width = 560 }: { open: boolean; onClose: () => void; children: ReactNode; width?: number }) {
  useEffect(() => {
    if (!open) return;
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector("[role=dialog]")) onClose();
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [open, onClose]);
  return createPortal(
    <AnimatePresence>
      {open && (
        <>
          <motion.div
            className="fixed inset-0 top-10 z-[60]"
            style={{ background: "var(--scrim)" }}
            initial={{ opacity: 0 }}
            animate={{ opacity: 0.6 }}
            exit={{ opacity: 0 }}
            onMouseDown={onClose}
          />
          <motion.aside
            initial={{ x: width + 40 }}
            animate={{ x: 0 }}
            exit={{ x: width + 40, transition: { type: "tween", duration: 0.2, ease: [0.4, 0, 1, 1] } }}
            transition={{ type: "spring", stiffness: 380, damping: 40 }}
            className="fixed right-2 top-12 bottom-2 z-[70] flex flex-col rounded-2xl border border-line bg-surface shadow-[var(--shadow-pop)] overflow-hidden"
            style={{ width }}
          >
            {children}
          </motion.aside>
        </>
      )}
    </AnimatePresence>,
    document.body,
  );
}

// ------------------------------------------------------------------ misc

export function Label({ children, hint }: { children: ReactNode; hint?: ReactNode }) {
  return (
    <div className="mb-1.5 flex items-baseline justify-between gap-2">
      <span className="text-xs font-medium text-muted">{children}</span>
      {hint && <span className="text-2xs text-faint">{hint}</span>}
    </div>
  );
}

export function Empty({ icon, title, children, action }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      className="flex flex-col items-center justify-center text-center px-6 py-14 gap-3"
    >
      {icon && <div className="grid place-items-center size-11 rounded-xl bg-raised text-muted border border-line">{icon}</div>}
      <div className="display text-md font-semibold">{title}</div>
      {children && <p className="max-w-sm text-sm text-muted">{children}</p>}
      {action}
    </motion.div>
  );
}

export function Spinner({ size = 14 }: { size?: number }) {
  return (
    <motion.span
      className="inline-block rounded-full border-2 border-line border-t-accent"
      style={{ width: size, height: size }}
      animate={{ rotate: 360 }}
      transition={{ repeat: Infinity, duration: 0.8, ease: "linear" }}
    />
  );
}

export function PageHeader({ title, subtitle, actions }: { title: ReactNode; subtitle?: ReactNode; actions?: ReactNode }) {
  return (
    <header className="flex items-end justify-between gap-6 px-8 pt-7 pb-5">
      <div className="min-w-0">
        <h1 className="display text-xl font-semibold leading-tight truncate">{title}</h1>
        {subtitle && <div className="mt-1 text-sm text-muted">{subtitle}</div>}
      </div>
      {actions && <div className="flex items-center gap-2 shrink-0">{actions}</div>}
    </header>
  );
}

export function Panel({ title, action, children, className }: { title?: ReactNode; action?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={clsx("rounded-2xl border border-line bg-surface shadow-[var(--shadow)]", className)}>
      {title && (
        <div className="flex items-center justify-between px-5 pt-4 pb-2">
          <h2 className="text-sm font-semibold">{title}</h2>
          {action}
        </div>
      )}
      {children}
    </section>
  );
}

/** Text input that commits on blur / Enter. */
export function InlineInput({
  value,
  onCommit,
  className,
  placeholder,
  multiline,
}: {
  value: string;
  onCommit: (v: string) => void;
  className?: string;
  placeholder?: string;
  multiline?: boolean;
}) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  const commit = () => {
    if (v !== value) onCommit(v);
  };
  if (multiline)
    return (
      <textarea
        className={clsx("field min-h-[38px] resize-none [field-sizing:content]", className)}
        value={v}
        placeholder={placeholder}
        rows={1}
        onChange={(e) => setV(e.target.value)}
        onBlur={commit}
      />
    );
  return (
    <input
      className={clsx("field", className)}
      value={v}
      placeholder={placeholder}
      onChange={(e) => setV(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
        if (e.key === "Escape") {
          setV(value);
          (e.target as HTMLInputElement).blur();
        }
      }}
    />
  );
}
