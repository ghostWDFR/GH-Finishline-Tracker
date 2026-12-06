import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { openUrl } from "@tauri-apps/plugin-opener";

/** Renders Markdown safely: no raw HTML, links open in the system browser. */
export function Markdown({ text, className }: { text: string; className?: string }) {
  return (
    <div className={`prose-md selectable ${className ?? ""}`}>
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          a: ({ href, children }) => (
            <a
              href={href}
              onClick={(e) => {
                e.preventDefault();
                if (href && /^https?:\/\//.test(href)) openUrl(href).catch(() => undefined);
              }}
            >
              {children}
            </a>
          ),
          input: (props) => <input {...props} disabled />,
        }}
      >
        {text.replace(/<!--[\s\S]*?-->/g, "")}
      </ReactMarkdown>
    </div>
  );
}
