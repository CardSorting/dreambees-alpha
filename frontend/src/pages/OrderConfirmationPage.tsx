// [LAYER: UI]
import { Link, useLocation } from "react-router-dom";
import { CheckCircle2 } from "lucide-react";
import { formatMoney, type Order } from "../types/store";

export function OrderConfirmationPage() {
  const location = useLocation();
  const order = (location.state as { order?: Order } | null)?.order;

  if (!order) {
    return (
      <div className="mx-auto max-w-2xl px-4 py-16 text-center">
        <h1 className="text-2xl font-bold text-slate-900">Order Confirmation</h1>
        <p className="mt-2 text-sm text-slate-500">Use Track Order to look up an existing order.</p>
        <Link to="/track-order" className="mt-4 inline-block text-sm font-semibold text-amber-700 hover:underline">
          Track Order
        </Link>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-2xl px-4 py-12 sm:px-6">
      <div className="rounded-2xl border border-slate-200 bg-white p-8">
        <div className="flex items-center gap-3 text-emerald-700 mb-4">
          <CheckCircle2 className="h-8 w-8" />
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider">Order Confirmed</p>
            <h1 className="text-2xl font-bold text-slate-900">{order.order_number}</h1>
          </div>
        </div>
        <p className="text-sm text-slate-600 mb-6">
          Thank you, <span className="font-medium text-slate-900">{order.customer_name}</span>. A confirmation for{" "}
          <span className="font-medium text-slate-900">{order.customer_email}</span> has been recorded.
        </p>

        <div className="border-t border-slate-100 pt-4">
          <h2 className="text-sm font-semibold text-slate-900 mb-3">Items</h2>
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
          <div className="border-t border-slate-200 mt-3 pt-3 flex justify-between font-bold text-slate-900">
            <span>Total Paid</span>
            <span>{formatMoney(order.total_cents, order.currency)}</span>
          </div>
        </div>

        <div className="mt-8 flex gap-3">
          <Link
            to="/catalog"
            className="rounded-lg bg-slate-900 px-4 py-2.5 text-sm font-semibold text-white hover:bg-slate-800"
          >
            Continue Shopping
          </Link>
          <Link
            to="/track-order"
            className="rounded-lg border border-slate-300 px-4 py-2.5 text-sm font-semibold text-slate-700 hover:bg-slate-50"
          >
            Track Order
          </Link>
        </div>
      </div>
    </div>
  );
}
