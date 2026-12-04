// [LAYER: UI]
import { useState } from "react";
import { CheckCircle2, Search } from "lucide-react";
import { api } from "../api/client";
import { formatMoney, type Order, type OrderStatus } from "../types/store";

const TIMELINE_STEPS: OrderStatus[] = ["paid", "processing", "shipped", "delivered"];

export function TrackOrderPage() {
  const [orderNumber, setOrderNumber] = useState("");
  const [email, setEmail] = useState("");
  const [order, setOrder] = useState<Order | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const handleTrack = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setOrder(null);
    setLoading(true);
    try {
      const found = await api.trackOrder(orderNumber.trim(), email.trim());
      setOrder(found);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Order not found");
    } finally {
      setLoading(false);
    }
  };

  const activeStepIndex = order ? TIMELINE_STEPS.indexOf(order.status) : -1;

  return (
    <div className="mx-auto max-w-2xl px-4 py-12 sm:px-6">
      <h1 className="text-3xl font-bold text-slate-900 mb-2">Track Order</h1>
      <p className="text-sm text-slate-500 mb-8">Enter your order number and checkout email.</p>

      <form onSubmit={handleTrack} className="rounded-xl border border-slate-200 bg-white p-6 space-y-4">
        <div>
          <label className="block text-xs font-medium text-slate-700 mb-1">Order Number</label>
          <input
            required
            placeholder="ORD-12345-ABCDEF"
            value={orderNumber}
            onChange={(e) => setOrderNumber(e.target.value)}
            className="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm uppercase"
          />
        </div>
        <div>
          <label className="block text-xs font-medium text-slate-700 mb-1">Email</label>
          <input
            required
            type="email"
            placeholder="buyer@example.com"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            className="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>
        <button
          type="submit"
          disabled={loading}
          className="inline-flex items-center gap-2 rounded-lg bg-slate-900 px-5 py-2.5 text-sm font-semibold text-white hover:bg-slate-800 cursor-pointer"
        >
          <Search className="h-4 w-4" />
          {loading ? "Looking up..." : "Find Order"}
        </button>
      </form>

      {error && (
        <div className="mt-6 rounded-xl border border-red-200 bg-red-50 p-4 text-sm text-red-700">
          {error}
        </div>
      )}

      {order && (
        <div className="mt-6 rounded-xl border border-slate-200 bg-white p-6 space-y-5">
          <div className="flex items-center justify-between">
            <div>
              <p className="text-xs text-slate-500">Order</p>
              <h2 className="text-lg font-bold text-slate-900">{order.order_number}</h2>
            </div>
            <span
              className={`rounded-full px-3 py-1 text-xs font-semibold uppercase ${
                order.status === "cancelled" || order.status === "refunded"
                  ? "bg-red-100 text-red-800"
                  : "bg-amber-100 text-amber-900"
              }`}
            >
              {order.status}
            </span>
          </div>

          {activeStepIndex >= 0 && (
            <div className="grid grid-cols-4 gap-2 pt-2">
              {TIMELINE_STEPS.map((step, idx) => {
                const done = idx <= activeStepIndex;
                return (
                  <div key={step} className="flex flex-col items-center text-center">
                    <div
                      className={`flex h-7 w-7 items-center justify-center rounded-full border text-xs font-bold ${
                        done
                          ? "border-emerald-600 bg-emerald-600 text-white"
                          : "border-slate-300 bg-white text-slate-400"
                      }`}
                    >
                      {done ? <CheckCircle2 className="h-4 w-4" /> : idx + 1}
                    </div>
                    <span
                      className={`mt-1.5 text-[11px] font-medium capitalize ${
                        done ? "text-slate-900" : "text-slate-400"
                      }`}
                    >
                      {step}
                    </span>
                  </div>
                );
              })}
            </div>
          )}

          {order.tracking_number && (
            <div className="rounded-lg bg-slate-50 p-3 text-sm">
              <span className="font-medium">Tracking:</span> {order.carrier} —{" "}
              <span className="font-mono">{order.tracking_number}</span>
            </div>
          )}

          <ul className="divide-y divide-slate-100 text-sm">
            {order.items.map((item) => (
              <li key={item.product_id} className="py-2 flex justify-between">
                <span>
                  {item.title} × {item.quantity}
                </span>
                <span className="font-medium">{formatMoney(item.line_total_cents, order.currency)}</span>
              </li>
            ))}
          </ul>
          <div className="border-t border-slate-200 pt-3 flex justify-between font-bold text-slate-900">
            <span>Total</span>
            <span>{formatMoney(order.total_cents, order.currency)}</span>
          </div>
        </div>
      )}
    </div>
  );
}
