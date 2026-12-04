// [LAYER: UI]
import { Link } from "react-router-dom";
import { Plus, Package } from "lucide-react";
import { formatMoney, type Product } from "../types/store";
import { useStore } from "../context/StoreContext";

export function ProductCard({ product }: { product: Product }) {
  const { cart, addToCart, notify } = useStore();
  const available = Math.max(0, product.stock_quantity - product.reserved_quantity);
  const inCartQty = cart?.items.find((i) => i.product_id === product.id)?.quantity ?? 0;

  const handleAdd = async (e: React.MouseEvent) => {
    e.preventDefault();
    try {
      await addToCart(product.id, 1);
    } catch (err) {
      notify(err instanceof Error ? err.message : "Failed to add", "err");
    }
  };

  return (
    <div className="group flex flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs transition hover:shadow-md">
      <Link to={`/product/${product.id}`} className="relative aspect-[4/3] bg-slate-100 flex items-center justify-center overflow-hidden">
        {product.image_url ? (
          <img
            src={product.image_url}
            alt={product.title}
            className="h-full w-full object-cover transition duration-300 group-hover:scale-105"
          />
        ) : (
          <div className="flex flex-col items-center justify-center text-slate-400">
            <Package className="h-10 w-10 mb-1 stroke-1" />
            <span className="text-xs font-mono uppercase tracking-wider">{product.category}</span>
          </div>
        )}
        {product.featured && (
          <span className="absolute top-2.5 left-2.5 rounded-full bg-amber-500 px-2.5 py-0.5 text-[11px] font-bold uppercase tracking-wide text-slate-950">
            Featured
          </span>
        )}
        {available > 0 && available <= 5 && (
          <span className="absolute bottom-2.5 left-2.5 rounded-full bg-red-600 px-2.5 py-0.5 text-[11px] font-semibold text-white">
            Only {available} left
          </span>
        )}
        {inCartQty > 0 && (
          <span className="absolute top-2.5 right-2.5 rounded-full bg-slate-900/90 px-2.5 py-0.5 text-[11px] font-semibold text-white">
            In cart ({inCartQty})
          </span>
        )}
      </Link>

      <div className="flex flex-1 flex-col p-4">
        <div className="flex items-start justify-between gap-2">
          <div>
            <p className="text-xs font-medium text-slate-500">{product.category}</p>
            <Link to={`/product/${product.id}`} className="font-semibold text-slate-900 hover:text-amber-600 line-clamp-1">
              {product.title}
            </Link>
          </div>
        </div>
        <p className="mt-1.5 text-sm text-slate-600 line-clamp-2 flex-1">{product.description}</p>

        <div className="mt-4 flex items-center justify-between pt-3 border-t border-slate-100">
          <div className="flex items-baseline gap-2">
            <span className="text-base font-bold text-slate-900">
              {formatMoney(product.price_cents, product.currency)}
            </span>
            {product.compare_at_price_cents && product.compare_at_price_cents > product.price_cents && (
              <span className="text-xs text-slate-400 line-through">
                {formatMoney(product.compare_at_price_cents, product.currency)}
              </span>
            )}
          </div>

          <button
            type="button"
            disabled={available === 0}
            onClick={handleAdd}
            className="inline-flex items-center gap-1 rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-semibold text-white hover:bg-slate-800 disabled:bg-slate-200 disabled:text-slate-400 cursor-pointer disabled:cursor-not-allowed"
          >
            <Plus className="h-3.5 w-3.5" />
            {available > 0 ? "Add" : "Sold out"}
          </button>
        </div>
      </div>
    </div>
  );
}
