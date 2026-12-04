// [LAYER: UI]
import { useEffect, useState } from "react";
import { Link, useParams } from "react-router-dom";
import { ArrowLeft, Package, ShoppingBag } from "lucide-react";
import { api } from "../api/client";
import { useStore } from "../context/StoreContext";
import { formatMoney, type Product } from "../types/store";

export function ProductPage() {
  const { id } = useParams<{ id: string }>();
  const { addToCart, notify } = useStore();
  const [product, setProduct] = useState<Product | null>(null);
  const [qty, setQty] = useState(1);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!id) return;
    api
      .getProduct(id)
      .then(setProduct)
      .catch((err) => setError(err instanceof Error ? err.message : "Product not found"));
  }, [id]);

  if (error) {
    return (
      <div className="mx-auto max-w-4xl px-4 py-16 text-center">
        <p className="text-slate-600 mb-4">{error}</p>
        <Link to="/catalog" className="text-sm font-semibold text-amber-700 hover:underline">
          Back to catalog
        </Link>
      </div>
    );
  }

  if (!product) {
    return <div className="mx-auto max-w-4xl px-4 py-16 text-center text-sm text-slate-500">Loading...</div>;
  }

  const available = Math.max(0, product.stock_quantity - product.reserved_quantity);

  const handleAdd = async () => {
    try {
      await addToCart(product.id, qty);
    } catch (err) {
      notify(err instanceof Error ? err.message : "Failed to add to cart", "err");
    }
  };

  return (
    <div className="mx-auto max-w-5xl px-4 py-10 sm:px-6">
      <Link to="/catalog" className="inline-flex items-center gap-1.5 text-sm font-medium text-slate-600 hover:text-slate-900 mb-6">
        <ArrowLeft className="h-4 w-4" />
        Back to Catalog
      </Link>

      <div className="grid grid-cols-1 gap-10 md:grid-cols-2 bg-white rounded-2xl border border-slate-200 p-6 sm:p-8">
        <div className="aspect-square rounded-xl bg-slate-100 flex items-center justify-center overflow-hidden">
          {product.image_url ? (
            <img src={product.image_url} alt={product.title} className="h-full w-full object-cover" />
          ) : (
            <div className="flex flex-col items-center text-slate-400">
              <Package className="h-16 w-16 stroke-1 mb-2" />
              <span className="text-xs font-mono uppercase">{product.sku}</span>
            </div>
          )}
        </div>

        <div className="flex flex-col">
          <span className="text-xs font-semibold uppercase tracking-wider text-amber-700">
            {product.category}
          </span>
          <h1 className="mt-1 text-3xl font-bold text-slate-900">{product.title}</h1>
          <p className="mt-1 text-xs font-mono text-slate-400">SKU: {product.sku}</p>

          <div className="mt-4 flex items-baseline gap-3">
            <span className="text-2xl font-bold text-slate-900">
              {formatMoney(product.price_cents, product.currency)}
            </span>
            {product.compare_at_price_cents && product.compare_at_price_cents > product.price_cents && (
              <span className="text-base text-slate-400 line-through">
                {formatMoney(product.compare_at_price_cents, product.currency)}
              </span>
            )}
          </div>

          <p className="mt-5 text-sm leading-relaxed text-slate-600">{product.description}</p>

          <div className="mt-6">
            <span
              className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                available > 0 ? "bg-emerald-50 text-emerald-700" : "bg-red-50 text-red-700"
              }`}
            >
              {available > 0 ? `${available} in stock` : "Out of stock"}
            </span>
          </div>

          <div className="mt-8 flex items-center gap-3">
            <input
              type="number"
              min={1}
              max={Math.max(1, available)}
              value={qty}
              onChange={(e) => setQty(Math.max(1, Number(e.target.value) || 1))}
              className="w-20 rounded-lg border border-slate-300 px-3 py-2.5 text-sm font-medium text-center"
            />
            <button
              type="button"
              disabled={available === 0}
              onClick={handleAdd}
              className="flex-1 inline-flex items-center justify-center gap-2 rounded-lg bg-slate-900 px-5 py-2.5 text-sm font-semibold text-white hover:bg-slate-800 disabled:bg-slate-200 disabled:text-slate-400 cursor-pointer disabled:cursor-not-allowed"
            >
              <ShoppingBag className="h-4 w-4" />
              Add to Cart
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
