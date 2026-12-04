// [LAYER: UI]
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { Minus, Plus, ShoppingBag, Trash2 } from "lucide-react";
import { useStore } from "../context/StoreContext";
import { formatMoney } from "../types/store";

export function CartPage() {
  const { store, cart, updateCartQty, removeCartItem, applyPromo, notify } = useStore();
  const [promoInput, setPromoInput] = useState("");
  const navigate = useNavigate();

  const items = cart?.items ?? [];
  const threshold = store?.free_shipping_threshold_cents ?? 7500;
  const discountedSubtotal = Math.max(0, (cart?.subtotal_cents ?? 0) - (cart?.discount_cents ?? 0));
  const remainingForFreeShipping = Math.max(0, threshold - discountedSubtotal);
  const shippingProgressPct = threshold > 0 ? Math.min(100, Math.round((discountedSubtotal / threshold) * 100)) : 100;

  const handleApplyPromo = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await applyPromo(promoInput.trim() || null);
    } catch (err) {
      notify(err instanceof Error ? err.message : "Promo failed", "err");
    }
  };

  if (items.length === 0) {
    return (
      <div className="mx-auto max-w-3xl px-4 py-20 text-center">
        <ShoppingBag className="mx-auto h-12 w-12 text-slate-300 mb-4" />
        <h1 className="text-2xl font-bold text-slate-900">Your cart is empty</h1>
        <p className="mt-2 text-sm text-slate-500">Add some items from the catalog to get started.</p>
        <Link
          to="/catalog"
          className="mt-6 inline-flex items-center rounded-lg bg-slate-900 px-5 py-2.5 text-sm font-semibold text-white hover:bg-slate-800"
        >
          Browse Catalog
        </Link>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-5xl px-4 py-10 sm:px-6">
      <h1 className="text-3xl font-bold text-slate-900 mb-8">Shopping Cart</h1>

      <div className="grid grid-cols-1 gap-8 lg:grid-cols-3">
        <div className="lg:col-span-2 space-y-4">
          {items.map((item) => (
            <div
              key={item.product_id}
              className="flex items-center justify-between gap-4 rounded-xl border border-slate-200 bg-white p-4"
            >
              <div className="min-w-0 flex-1">
                <Link
                  to={`/product/${item.product_id}`}
                  className="font-semibold text-slate-900 hover:text-amber-700"
                >
                  {item.title}
                </Link>
                <p className="text-xs font-mono text-slate-400 mt-0.5">SKU: {item.sku}</p>
                <p className="text-sm font-medium text-slate-700 mt-1">
                  {formatMoney(item.unit_price_cents, cart?.currency)} each
                </p>
              </div>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => updateCartQty(item.product_id, Math.max(0, item.quantity - 1))}
                  className="rounded-md border border-slate-200 p-1.5 text-slate-600 hover:bg-slate-100 cursor-pointer"
                  aria-label="Decrease quantity"
                >
                  <Minus className="h-3.5 w-3.5" />
                </button>
                <span className="w-8 text-center text-sm font-semibold">{item.quantity}</span>
                <button
                  type="button"
                  onClick={() =>
                    updateCartQty(item.product_id, item.quantity + 1).catch((err) =>
                      notify(err instanceof Error ? err.message : "Stock limit reached", "err"),
                    )
                  }
                  className="rounded-md border border-slate-200 p-1.5 text-slate-600 hover:bg-slate-100 cursor-pointer"
                  aria-label="Increase quantity"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>

              <div className="text-right min-w-[5rem]">
                <p className="font-bold text-slate-900">
                  {formatMoney(item.unit_price_cents * item.quantity, cart?.currency)}
                </p>
                <button
                  type="button"
                  onClick={() => removeCartItem(item.product_id)}
                  className="mt-1 inline-flex items-center gap-1 text-xs text-red-600 hover:underline cursor-pointer"
                >
                  <Trash2 className="h-3 w-3" />
                  Remove
                </button>
              </div>
            </div>
          ))}
        </div>

        <div className="rounded-xl border border-slate-200 bg-white p-6 h-fit">
          <h2 className="text-lg font-bold text-slate-900 mb-4">Order Summary</h2>

          <div className="mb-4 rounded-lg bg-slate-50 p-3">
            <p className="text-xs font-medium text-slate-700 mb-1.5">
              {remainingForFreeShipping === 0
                ? "Free shipping unlocked!"
                : `Add ${formatMoney(remainingForFreeShipping, cart?.currency)} more for free shipping`}
            </p>
            <div className="h-1.5 w-full rounded-full bg-slate-200 overflow-hidden">
              <div
                className="h-full bg-emerald-600 transition-all duration-300"
                style={{ width: `${shippingProgressPct}%` }}
              />
            </div>
          </div>

          <form onSubmit={handleApplyPromo} className="flex gap-2 mb-5">
            <input
              type="text"
              value={promoInput}
              onChange={(e) => setPromoInput(e.target.value)}
              placeholder={cart?.promo_code ? `Applied: ${cart.promo_code}` : "Promo code (e.g. WELCOME10)"}
              className="flex-1 rounded-lg border border-slate-300 px-3 py-2 text-xs uppercase focus:border-slate-900 focus:outline-none"
            />
            <button
              type="submit"
              className="rounded-lg border border-slate-300 px-3 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 cursor-pointer"
            >
              Apply
            </button>
            {cart?.promo_code && (
              <button
                type="button"
                onClick={() => applyPromo(null)}
                className="rounded-lg border border-red-200 px-2.5 py-2 text-xs font-semibold text-red-600 hover:bg-red-50 cursor-pointer"
                aria-label="Clear promo code"
              >
                ×
              </button>
            )}
          </form>

          {cart && (
            <dl className="space-y-2.5 text-sm border-t border-slate-100 pt-4">
              <div className="flex justify-between">
                <dt className="text-slate-500">Subtotal</dt>
                <dd className="font-medium text-slate-900">{formatMoney(cart.subtotal_cents, cart.currency)}</dd>
              </div>
              {cart.discount_cents > 0 && (
                <div className="flex justify-between text-emerald-700">
                  <dt>Discount ({cart.promo_code})</dt>
                  <dd>-{formatMoney(cart.discount_cents, cart.currency)}</dd>
                </div>
              )}
              <div className="flex justify-between">
                <dt className="text-slate-500">Shipping</dt>
                <dd className="font-medium text-slate-900">
                  {cart.shipping_cents === 0 ? "Free" : formatMoney(cart.shipping_cents, cart.currency)}
                </dd>
              </div>
              <div className="flex justify-between">
                <dt className="text-slate-500">Estimated Tax</dt>
                <dd className="font-medium text-slate-900">{formatMoney(cart.tax_cents, cart.currency)}</dd>
              </div>
              <div className="flex justify-between border-t border-slate-200 pt-3 text-base font-bold text-slate-900">
                <dt>Total</dt>
                <dd>{formatMoney(cart.total_cents, cart.currency)}</dd>
              </div>
            </dl>
          )}

          <button
            type="button"
            onClick={() => navigate("/checkout")}
            className="mt-6 w-full rounded-lg bg-slate-900 px-4 py-3 text-sm font-semibold text-white hover:bg-slate-800 cursor-pointer"
          >
            Proceed to Checkout
          </button>
        </div>
      </div>
    </div>
  );
}
