// [LAYER: UI]
import React from "react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { StoreProvider } from "./context/StoreContext";
import { Layout } from "./components/Layout";
import { HomePage } from "./pages/HomePage";
import { CatalogPage } from "./pages/CatalogPage";
import { ProductPage } from "./pages/ProductPage";
import { CartPage } from "./pages/CartPage";
import { CheckoutPage } from "./pages/CheckoutPage";
import { OrderConfirmationPage } from "./pages/OrderConfirmationPage";
import { TrackOrderPage } from "./pages/TrackOrderPage";
import { PageView } from "./pages/PageView";
import { AccountPage } from "./pages/AccountPage";
import { AdminPage } from "./pages/AdminPage";
import { MicroStudioPage } from "./pages/MicroStudioPage";
import { LandingPage } from "./pages/LandingPage";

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

export function App() {
  return (
    <ErrorBoundary>
      <BrowserRouter>
        <StoreProvider>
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
        </StoreProvider>
      </BrowserRouter>
    </ErrorBoundary>
  );
}

export default App;
