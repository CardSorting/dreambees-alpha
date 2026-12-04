// [LAYER: UI]
import { useEffect, useState } from "react";
import { useParams } from "react-router-dom";
import { api } from "../api/client";
import type { StorePage } from "../types/store";

export function PageView() {
  const { slug } = useParams<{ slug: string }>();
  const [page, setPage] = useState<StorePage | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!slug) return;
    setError(null);
    api
      .getPage(slug)
      .then(setPage)
      .catch((err) => setError(err instanceof Error ? err.message : "Page not found"));
  }, [slug]);

  if (error) {
    return <div className="mx-auto max-w-3xl px-4 py-16 text-center text-slate-500">{error}</div>;
  }
  if (!page) {
    return <div className="mx-auto max-w-3xl px-4 py-16 text-center text-sm text-slate-500">Loading...</div>;
  }

  return (
    <div className="mx-auto max-w-3xl px-4 py-12 sm:px-6">
      <article className="rounded-2xl border border-slate-200 bg-white p-8">
        <div className="prose-press" dangerouslySetInnerHTML={{ __html: page.body_html }} />
        <p className="mt-8 border-t border-slate-100 pt-4 text-xs font-mono text-slate-400">
          HEAV3NS-PRESS CAS: {page.content_hash.slice(0, 16)}...
        </p>
      </article>
    </div>
  );
}
