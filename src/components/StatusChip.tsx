import { cn } from "@/lib/utils";

interface Meta {
  label: string;
  dot: string;
  text: string;
  bg: string;
}

// Keyed by a normalized status (lowercase, letters only) so serde camelCase casing is irrelevant.
const STATUS_META: Record<string, Meta> = {
  uptodate: { label: "Up to date", dot: "bg-emerald-400", text: "text-emerald-300", bg: "bg-emerald-500/10" },
  needsindex: { label: "Needs index", dot: "bg-amber-400", text: "text-amber-300", bg: "bg-amber-500/10" },
  updating: { label: "Updating", dot: "bg-sky-400", text: "text-sky-300", bg: "bg-sky-500/10" },
  installingdeps: { label: "Installing", dot: "bg-sky-400", text: "text-sky-300", bg: "bg-sky-500/10" },
  indexing: { label: "Indexing", dot: "bg-sky-400", text: "text-sky-300", bg: "bg-sky-500/10" },
  uploading: { label: "Uploading", dot: "bg-sky-400", text: "text-sky-300", bg: "bg-sky-500/10" },
  propen: { label: "PR open", dot: "bg-teal-400", text: "text-teal-300", bg: "bg-teal-500/10" },
  skipped: { label: "Skipped", dot: "bg-zinc-400", text: "text-zinc-300", bg: "bg-zinc-500/10" },
  failed: { label: "Failed", dot: "bg-red-400", text: "text-red-300", bg: "bg-red-500/10" },
  unknown: { label: "Unknown", dot: "bg-zinc-500", text: "text-zinc-400", bg: "bg-zinc-500/10" },
};

function normalize(s: string): string {
  return s.toLowerCase().replace(/[^a-z]/g, "");
}

export function StatusChip({ status }: { status: string }) {
  const meta = STATUS_META[normalize(status)] ?? STATUS_META.unknown;
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-medium",
        meta.bg,
        meta.text,
      )}
    >
      <span className={cn("h-1.5 w-1.5 rounded-full", meta.dot)} />
      {meta.label}
    </span>
  );
}
