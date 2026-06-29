import { ipc } from "@/lib/ipc";

const URL_RE = /(https?:\/\/[^\s()]+)/g;
const isUrl = (s: string) => /^https?:\/\//.test(s);

/// Render a status message, turning any http(s) URL into a clickable link opened in the browser.
export function MessageWithLinks({ text, className }: { text: string; className?: string }) {
  const parts = text.split(URL_RE);
  return (
    <span className={className}>
      {parts.map((p, i) =>
        isUrl(p) ? (
          <button
            key={i}
            onClick={() => void ipc.openUrl(p)}
            className="text-sky-400 underline hover:text-sky-300"
          >
            {p}
          </button>
        ) : (
          <span key={i}>{p}</span>
        ),
      )}
    </span>
  );
}
