// [LAYER: UI]
import React, { createContext, useCallback, useContext, useEffect, useState } from "react";
import { api, getAuthToken, setAuthToken } from "../api/client";
import type { Cart, PageSummary, PublicUser, StoreConfig } from "../types/store";

interface ToastMsg {
  id: number;
  text: string;
  kind: "ok" | "err";
}

interface StoreContextValue {
  store: StoreConfig | null;
  pages: PageSummary[];
  cart: Cart | null;
  user: PublicUser | null;
  loading: boolean;
  refreshStore: () => Promise<void>;
  refreshCart: () => Promise<void>;
  addToCart: (productId: string, quantity?: number) => Promise<void>;
  updateCartQty: (productId: string, quantity: number) => Promise<void>;
  removeCartItem: (productId: string) => Promise<void>;
  applyPromo: (code: string | null) => Promise<void>;
  login: (email: string, password: string) => Promise<PublicUser>;
  register: (email: string, name: string, password: string) => Promise<PublicUser>;
  logout: () => Promise<void>;
  notify: (text: string, kind?: "ok" | "err") => void;
}

const StoreContext = createContext<StoreContextValue | null>(null);

export function StoreProvider({ children }: { children: React.ReactNode }) {
  const [store, setStore] = useState<StoreConfig | null>(null);
  const [pages, setPages] = useState<PageSummary[]>([]);
  const [cart, setCart] = useState<Cart | null>(null);
  const [user, setUser] = useState<PublicUser | null>(null);
  const [loading, setLoading] = useState(true);
  const [toasts, setToasts] = useState<ToastMsg[]>([]);

  const notify = useCallback((text: string, kind: "ok" | "err" = "ok") => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, text, kind }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 3200);
  }, []);

  const refreshStore = useCallback(async () => {
    const res = await api.getStore();
    setStore(res.store);
    setPages(res.pages);
  }, []);

  const refreshCart = useCallback(async () => {
    const c = await api.getCart();
    setCart(c);
  }, []);

  useEffect(() => {
    let mounted = true;
    async function init() {
      try {
        await Promise.all([
          refreshStore(),
          refreshCart(),
          (async () => {
            if (getAuthToken()) {
              try {
                const me = await api.me();
                if (mounted) setUser(me.user);
              } catch {
                setAuthToken(null);
              }
            }
          })(),
        ]);
      } finally {
        if (mounted) setLoading(false);
      }
    }
    init();
    return () => {
      mounted = false;
    };
  }, [refreshStore, refreshCart]);

  const addToCart = useCallback(
    async (productId: string, quantity = 1) => {
      const updated = await api.addCartItem(productId, quantity);
      setCart(updated);
      notify("Added to cart");
    },
    [notify],
  );

  const updateCartQty = useCallback(async (productId: string, quantity: number) => {
    const updated = await api.updateCartItem(productId, quantity);
    setCart(updated);
  }, []);

  const removeCartItem = useCallback(
    async (productId: string) => {
      const updated = await api.removeCartItem(productId);
      setCart(updated);
      notify("Removed from cart");
    },
    [notify],
  );

  const applyPromo = useCallback(
    async (code: string | null) => {
      const updated = await api.applyPromo(code);
      setCart(updated);
      if (code && updated.promo_code) {
        notify(`Applied ${updated.promo_code}`);
      } else if (code && !updated.promo_code) {
        notify("Promo code invalid or minimum not met", "err");
      } else {
        notify("Removed promo code");
      }
    },
    [notify],
  );

  const login = useCallback(
    async (email: string, password: string) => {
      const res = await api.login({ email, password });
      setAuthToken(res.token);
      setUser(res.user);
      await refreshCart();
      notify(`Signed in as ${res.user.name}`);
      return res.user;
    },
    [refreshCart, notify],
  );

  const register = useCallback(
    async (email: string, name: string, password: string) => {
      const res = await api.register({ email, name, password });
      setAuthToken(res.token);
      setUser(res.user);
      await refreshCart();
      notify(`Welcome, ${res.user.name}`);
      return res.user;
    },
    [refreshCart, notify],
  );

  const logout = useCallback(async () => {
    try {
      await api.logout();
    } finally {
      setAuthToken(null);
      setUser(null);
      await refreshCart();
      notify("Signed out");
    }
  }, [refreshCart, notify]);

  return (
    <StoreContext.Provider
      value={{
        store,
        pages,
        cart,
        user,
        loading,
        refreshStore,
        refreshCart,
        addToCart,
        updateCartQty,
        removeCartItem,
        applyPromo,
        login,
        register,
        logout,
        notify,
      }}
    >
      {children}
      <div className="fixed bottom-4 right-4 z-50 flex flex-col gap-2">
        {toasts.map((t) => (
          <div
            key={t.id}
            className={`rounded-lg px-4 py-2.5 text-sm font-medium text-white shadow-lg ${
              t.kind === "err" ? "bg-red-600" : "bg-slate-900"
            }`}
          >
            {t.text}
          </div>
        ))}
      </div>
    </StoreContext.Provider>
  );
}

export function useStore(): StoreContextValue {
  const ctx = useContext(StoreContext);
  if (!ctx) throw new Error("useStore must be used inside StoreProvider");
  return ctx;
}
