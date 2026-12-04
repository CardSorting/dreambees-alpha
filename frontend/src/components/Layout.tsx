// [LAYER: UI]
import React, { useState } from "react";
import { Link, NavLink } from "react-router-dom";
import { ShoppingBag, ShieldCheck, User, Menu, X, Store } from "lucide-react";
import { useStore } from "../context/StoreContext";

export function Layout({ children }: { children: React.ReactNode }) {
  const { store, pages, cart, user } = useStore();
  const [mobileOpen, setMobileOpen] = useState(false);
  const itemCount = cart?.items.reduce((acc, i) => acc + i.quantity, 0) ?? 0;

  return (
    <div className="min-h-screen flex flex-col bg-slate-50 text-slate-900">
      <header className="sticky top-0 z-40 border-b border-slate-200 bg-white/95 backdrop-blur">
        <div className="mx-auto flex h-16 max-w-6xl items-center justify-between px-4 sm:px-6">
          <div className="flex items-center gap-6">
            <button
              type="button"
              onClick={() => setMobileOpen((v) => !v)}
              className="md:hidden inline-flex items-center rounded-lg p-1.5 text-slate-600 hover:bg-slate-100 cursor-pointer"
              aria-label="Toggle navigation"
            >
              {mobileOpen ? <X className="h-5 w-5" /> : <Menu className="h-5 w-5" />}
            </button>
            <Link to="/" className="flex items-center gap-2 font-bold text-lg tracking-tight text-slate-900">
              <span className="inline-flex h-8 w-8 items-center justify-center rounded-lg bg-amber-500 text-white">
                <Store className="h-4 w-4" />
              </span>
              <span>{store?.store_name ?? "Dreambees Store"}</span>
            </Link>
            <nav className="hidden md:flex items-center gap-6 text-sm font-medium text-slate-600">
              <NavLink
                to="/catalog"
                className={({ isActive }) =>
                  isActive ? "text-slate-950 font-semibold" : "hover:text-slate-900"
                }
              >
                Catalog
              </NavLink>
              <NavLink
                to="/track-order"
                className={({ isActive }) =>
                  isActive ? "text-slate-950 font-semibold" : "hover:text-slate-900"
                }
              >
                Track Order
              </NavLink>
              {pages.map((p) => (
                <NavLink
                  key={p.slug}
                  to={`/pages/${p.slug}`}
                  className={({ isActive }) =>
                    isActive ? "text-slate-950 font-semibold" : "hover:text-slate-900"
                  }
                >
                  {p.title}
                </NavLink>
              ))}
            </nav>
          </div>

          <div className="flex items-center gap-2 sm:gap-3">
            {user?.role === "admin" && (
              <Link
                to="/admin"
                className="inline-flex items-center gap-1.5 rounded-lg border border-amber-200 bg-amber-50 px-3 py-1.5 text-xs font-semibold text-amber-900 hover:bg-amber-100"
              >
                <ShieldCheck className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">Admin</span>
              </Link>
            )}
            <Link
              to="/account"
              className="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-100"
            >
              <User className="h-4 w-4" />
              <span className="hidden sm:inline">{user ? user.name : "Account"}</span>
            </Link>
            <Link
              to="/cart"
              className="relative inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-3.5 py-2 text-sm font-semibold text-white hover:bg-slate-800"
            >
              <ShoppingBag className="h-4 w-4" />
              <span>Cart</span>
              {itemCount > 0 && (
                <span className="ml-0.5 inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-amber-500 px-1.5 text-xs font-bold text-slate-950">
                  {itemCount}
                </span>
              )}
            </Link>
          </div>
        </div>

        {mobileOpen && (
          <nav className="md:hidden border-t border-slate-100 bg-white px-4 py-3 space-y-2 text-sm font-medium text-slate-700">
            <Link to="/catalog" onClick={() => setMobileOpen(false)} className="block py-1.5 hover:text-slate-950">
              Catalog
            </Link>
            <Link to="/track-order" onClick={() => setMobileOpen(false)} className="block py-1.5 hover:text-slate-950">
              Track Order
            </Link>
            {pages.map((p) => (
              <Link
                key={p.slug}
                to={`/pages/${p.slug}`}
                onClick={() => setMobileOpen(false)}
                className="block py-1.5 hover:text-slate-950"
              >
                {p.title}
              </Link>
            ))}
          </nav>
        )}
      </header>

      <main className="flex-1">{children}</main>

      <footer className="border-t border-slate-200 bg-white mt-16">
        <div className="mx-auto max-w-6xl px-4 py-8 sm:px-6 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4 text-sm text-slate-500">
          <div>
            <p className="font-semibold text-slate-800">{store?.store_name ?? "Dreambees Store"}</p>
            <p className="text-xs mt-0.5">{store?.tagline ?? "Single-tenant storefront powered by WAL/CAS & HEAV3NS-PRESS."}</p>
          </div>
          <div className="flex flex-wrap items-center gap-5">
            <Link to="/catalog" className="hover:text-slate-900">Catalog</Link>
            <Link to="/track-order" className="hover:text-slate-900">Track Order</Link>
            {pages.map((p) => (
              <Link key={p.slug} to={`/pages/${p.slug}`} className="hover:text-slate-900">
                {p.title}
              </Link>
            ))}
            <Link to="/admin" className="hover:text-slate-900">Admin</Link>
          </div>
        </div>
      </footer>
    </div>
  );
}
