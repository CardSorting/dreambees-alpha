// [LAYER: UI]
import { microApi } from "../api/microClient.ts";
import {
  getByokChannelSchema,
  type ByokChannel,
  type ByokChannelConfigUpdate,
  type ByokChannelInfo,
  type ByokChannelVerifyRequest,
  type ByokOverview,
  type ByokProviderHealth,
  type ByokProviderPreset,
  type ByokVerificationState,
  type RegisteredProviderSummary,
} from "../types/micro.ts";
import { byokProviderFactory, type ByokProviderFactory } from "./factory.ts";

/**
 * Frontend `ByokChannelRouter`: routes Settings UI actions to the dedicated
 * Image Models (`/api/micro/byok/image/*` · `/settings/byok/image`) or
 * AI Text Models (`/api/micro/byok/text/*` · `/settings/byok/text`) channel
 * and exposes live router health & circuit-breaker recovery controls.
 */
export class ByokChannelRouter {
  readonly factory: ByokProviderFactory;

  constructor(factory: ByokProviderFactory = byokProviderFactory) {
    this.factory = factory;
  }

  schema(channel: ByokChannel) {
    return getByokChannelSchema(channel);
  }

  fallbackPresets(channel: ByokChannel): ByokProviderPreset[] {
    return this.factory.presetsForChannel(channel);
  }

  getOverview(): Promise<ByokOverview> {
    return microApi.byokOverview();
  }

  listProviders(channel?: ByokChannel): Promise<{ providers: RegisteredProviderSummary[] }> {
    return microApi.byokProviders(channel);
  }

  getChannelInfo(channel: ByokChannel): Promise<ByokChannelInfo> {
    return microApi.byokChannelInfo(channel);
  }

  updateConfig(channel: ByokChannel, update: ByokChannelConfigUpdate): Promise<ByokChannelInfo> {
    return microApi.updateByokChannelConfig(channel, update);
  }

  verifyConnection(
    channel: ByokChannel,
    req: ByokChannelVerifyRequest = {},
  ): Promise<ByokVerificationState> {
    return microApi.verifyByokChannelConnection(channel, req);
  }

  getRouterHealth(): Promise<{ providers: ByokProviderHealth[] }> {
    return microApi.byokRouterHealth();
  }

  resetRouterCircuit(providerId?: string): Promise<{ providers: ByokProviderHealth[] }> {
    return microApi.resetByokRouterCircuit(providerId);
  }
}

export const byokChannelRouter = new ByokChannelRouter();
