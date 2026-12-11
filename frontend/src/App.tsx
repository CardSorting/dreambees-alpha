// [LAYER: UI]
import React, { Suspense, useEffect } from "react";
import { BrowserRouter, Navigate, Route, Routes, useLocation } from "react-router-dom";
import { Layout } from "./components/Layout";
import { LoadingState } from "./components/StateViews";
import { StoreProvider } from "./context/StoreContext";
import {
  attemptStaleChunkReload,
  isDynamicImportError,
  lazyWithRetry as lazy,
} from "./lib/lazy-import";

const LandingPage = lazy(() =>
  import("./pages/LandingPage").then((m) => ({ default: m.LandingPage })),
);
const MicroStudioPage = lazy(() =>
  import("./pages/MicroStudioPage").then((m) => ({ default: m.MicroStudioPage })),
);
const HomePage = lazy(() => import("./pages/HomePage").then((m) => ({ default: m.HomePage })));
const CatalogPage = lazy(() =>
  import("./pages/CatalogPage").then((m) => ({ default: m.CatalogPage })),
);
const ProductPage = lazy(() =>
  import("./pages/ProductPage").then((m) => ({ default: m.ProductPage })),
);
const CartPage = lazy(() => import("./pages/CartPage").then((m) => ({ default: m.CartPage })));
const CheckoutPage = lazy(() =>
  import("./pages/CheckoutPage").then((m) => ({ default: m.CheckoutPage })),
);
const OrderConfirmationPage = lazy(() =>
  import("./pages/OrderConfirmationPage").then((m) => ({ default: m.OrderConfirmationPage })),
);
const TrackOrderPage = lazy(() =>
  import("./pages/TrackOrderPage").then((m) => ({ default: m.TrackOrderPage })),
);
const PageView = lazy(() => import("./pages/PageView").then((m) => ({ default: m.PageView })));
const AccountPage = lazy(() =>
  import("./pages/AccountPage").then((m) => ({ default: m.AccountPage })),
);
const AdminPage = lazy(() =>
  import("./pages/AdminPage").then((m) => ({ default: m.AdminPage })),
);

function RouteChunkPrefetcher() {
  const { pathname } = useLocation();
  useEffect(() => {
    if (pathname === "/") {
      void import("./pages/MicroStudioPage").catch(() => undefined);
    } else if (pathname === "/store") {
      void import("./pages/CatalogPage").catch(() => undefined);
    } else if (pathname === "/catalog" || pathname.startsWith("/product/")) {
      void import("./pages/CartPage").catch(() => undefined);
    } else if (pathname === "/cart") {
      void import("./pages/CheckoutPage").catch(() => undefined);
    }
  }, [pathname]);
  return null;
}

class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  { hasError: boolean; message: string }
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { hasError: false, message: "" };
  }

  static getDerivedStateFromError(error: Error) {
    return { hasError: true, message: error.message };
  }

  componentDidCatch(error: Error) {
    if (isDynamicImportError(error)) {
      attemptStaleChunkReload();
    }
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="mx-auto max-w-lg px-4 py-20 text-center">
          <h1 className="text-xl font-bold text-slate-900">Something went wrong</h1>
          <p className="mt-2 text-sm text-slate-600">{this.state.message}</p>
          <button
            type="button"
            onClick={() => window.location.assign("/")}
            className="mt-6 rounded-lg bg-slate-900 px-4 py-2 text-sm font-semibold text-white"
          >
            Reload Store
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

function RouteFallback() {
  return (
    <div className="mx-auto max-w-xl px-4 py-16">
      <LoadingState label="Loading view…" />
    </div>
  );
}

export function App() {
  return (
    <ErrorBoundary>
      <BrowserRouter>
        <StoreProvider>
          <RouteChunkPrefetcher />
          <Suspense fallback={<RouteFallback />}>
            <Routes>
              <Route path="/" element={<LandingPage />} />
              <Route element={<MicroStudioPage />}>
                <Route path="/create" element={null} />
                <Route path="/chat" element={null} />
                <Route path="/chat/:sessionId" element={null} />
                <Route path="/library" element={null} />
                <Route path="/prompts" element={null} />
                <Route path="/settings" element={null} />
                <Route path="/settings/byok/image" element={null} />
                <Route path="/settings/byok/image/:providerId" element={null} />
                <Route path="/settings/byok/image/:providerId/*" element={null} />
                <Route path="/settings/byok/text" element={null} />
                <Route path="/settings/byok/text/:providerId" element={null} />
                <Route path="/settings/byok/text/:providerId/*" element={null} />
              </Route>
              <Route
                path="/store"
                element={
                  <Layout>
                    <HomePage />
                  </Layout>
                }
              />
              <Route
                path="/catalog"
                element={
                  <Layout>
                    <CatalogPage />
                  </Layout>
                }
              />
              <Route
                path="/product/:id"
                element={
                  <Layout>
                    <ProductPage />
                  </Layout>
                }
              />
              <Route
                path="/cart"
                element={
                  <Layout>
                    <CartPage />
                  </Layout>
                }
              />
              <Route
                path="/checkout"
                element={
                  <Layout>
                    <CheckoutPage />
                  </Layout>
                }
              />
              <Route
                path="/order-confirmation"
                element={
                  <Layout>
                    <OrderConfirmationPage />
                  </Layout>
                }
              />
              <Route
                path="/track-order"
                element={
                  <Layout>
                    <TrackOrderPage />
                  </Layout>
                }
              />
              <Route
                path="/pages/:slug"
                element={
                  <Layout>
                    <PageView />
                  </Layout>
                }
              />
              <Route
                path="/account"
                element={
                  <Layout>
                    <AccountPage />
                  </Layout>
                }
              />
              <Route
                path="/admin"
                element={
                  <Layout>
                    <AdminPage />
                  </Layout>
                }
              />
              <Route path="*" element={<Navigate to="/" replace />} />
            </Routes>
          </Suspense>
        </StoreProvider>
      </BrowserRouter>
    </ErrorBoundary>
  );
}
