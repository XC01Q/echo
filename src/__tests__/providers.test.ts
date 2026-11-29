import { describe, expect, it } from 'vitest';
import {
  canProviderUseNativeAudio,
  canProviderUseVision,
  canUseLocalFreePricing,
  defaultCapabilitiesForKind,
  defaultPricingForKind,
  echoApi,
  isPaidPricingTier,
  isProviderBlockedByFreeOnly,
  isUpcomingLocalKind,
} from '../lib/tauri';
import { en } from '../i18n/en';
import { uk } from '../i18n/uk';
import { ru } from '../i18n/ru';
import type { ProviderConfig, ProviderSummary } from '../types/echo';

describe('provider capability gating helpers', () => {
  it('gates vision and native audio based on provider capabilities', () => {
    const geminiSummary: ProviderSummary = {
      config: {
        id: 'default-gemini',
        name: 'Gemini',
        kind: 'gemini',
        enabled: true,
        base_url: null,
        default_model: 'gemini-3.8-flash',
        live_model: 'gemini-3.8-live',
        pricing_tier: 'verified_free_tier',
        paid_consent_acknowledged: false,
        timeout_secs: 30,
        temperature: 0.4,
        max_output_tokens: 2048,
        secret_key_id: 'gemini_api_key',
      },
      capabilities: defaultCapabilitiesForKind('gemini'),
      has_secret: false,
      secret_masked: null,
    };

    const groqSummary: ProviderSummary = {
      ...geminiSummary,
      config: { ...geminiSummary.config, id: 'groq-1', kind: 'groq' },
      capabilities: defaultCapabilitiesForKind('groq'),
    };

    expect(canProviderUseVision(geminiSummary)).toBe(true);
    expect(canProviderUseNativeAudio(geminiSummary)).toBe(true);
    expect(canProviderUseVision(groqSummary)).toBe(false);
    expect(canProviderUseNativeAudio(groqSummary)).toBe(false);
    expect(canProviderUseVision(null)).toBe(false);
    expect(canProviderUseNativeAudio(undefined)).toBe(false);
  });

  it('identifies upcoming local provider kinds', () => {
    expect(isUpcomingLocalKind('ollama')).toBe(true);
    expect(isUpcomingLocalKind('lm_studio')).toBe(true);
    expect(isUpcomingLocalKind('llama_cpp_server')).toBe(true);
    expect(isUpcomingLocalKind('open_ai')).toBe(false);
    expect(isUpcomingLocalKind('gemini')).toBe(false);
  });
});

describe('pricing & billing guard helpers', () => {
  it('maps default pricing tiers and enforces free_only blocking', () => {
    expect(defaultPricingForKind('gemini')).toBe('verified_free_tier');
    expect(defaultPricingForKind('open_router')).toBe('verified_free_tier');
    expect(defaultPricingForKind('groq')).toBe('potentially_paid');
    expect(defaultPricingForKind('open_ai')).toBe('potentially_paid');
    expect(defaultPricingForKind('open_ai_compatible')).toBe('unknown_pricing');
    expect(defaultPricingForKind('ollama')).toBe('local_free');

    expect(canUseLocalFreePricing('ollama', null)).toBe(true);
    expect(canUseLocalFreePricing('lm_studio', null)).toBe(true);
    expect(canUseLocalFreePricing('llama_cpp_server', null)).toBe(true);
    expect(canUseLocalFreePricing('open_ai_compatible', 'http://127.0.0.1:8080/v1')).toBe(true);
    expect(canUseLocalFreePricing('open_ai_compatible', 'http://localhost:11434/v1')).toBe(true);
    expect(canUseLocalFreePricing('open_ai_compatible', 'https://api.example.com/v1')).toBe(false);
    expect(canUseLocalFreePricing('open_ai', null)).toBe(false);
    expect(canUseLocalFreePricing('gemini', null)).toBe(false);

    expect(isPaidPricingTier('potentially_paid')).toBe(true);
    expect(isPaidPricingTier('unknown_pricing')).toBe(true);
    expect(isPaidPricingTier('verified_free_tier')).toBe(false);
    expect(isPaidPricingTier('local_free')).toBe(false);

    expect(isProviderBlockedByFreeOnly('free_only', 'potentially_paid')).toBe(true);
    expect(isProviderBlockedByFreeOnly('free_only', 'unknown_pricing')).toBe(true);
    expect(isProviderBlockedByFreeOnly('free_only', 'verified_free_tier')).toBe(false);
    expect(isProviderBlockedByFreeOnly('credits_paid', 'potentially_paid')).toBe(false);
  });

  it('defaults active_stt_engine to gemini_live', async () => {
    const settings = await echoApi.getSettings();
    expect(settings.active_stt_engine).toBe('gemini_live');
  });

  it('provides localized pricing tier labels across en, uk, and ru', () => {
    for (const dict of [en, uk, ru]) {
      expect(dict.providers.pricingTiers.local_free).toBeTruthy();
      expect(dict.providers.pricingTiers.verified_free_tier).toBeTruthy();
      expect(dict.providers.pricingTiers.potentially_paid).toBeTruthy();
      expect(dict.providers.pricingTiers.unknown_pricing).toBeTruthy();
    }
  });
});

describe('preview provider CRUD fallback', () => {
  it('lists, saves, toggles, tests, discovers, and deletes custom providers while protecting default-gemini', async () => {
    const initial = await echoApi.listProviders();
    expect(initial.some((p) => p.config.id === 'default-gemini')).toBe(true);

    const custom: ProviderConfig = {
      id: 'test-openrouter',
      name: 'OpenRouter Test',
      kind: 'open_router',
      enabled: true,
      base_url: null,
      default_model: 'meta-llama/llama-3.3-70b-instruct:free',
      live_model: null,
      pricing_tier: 'verified_free_tier',
      paid_consent_acknowledged: false,
      timeout_secs: 30,
      temperature: 0.5,
      max_output_tokens: 1024,
      secret_key_id: 'provider_test_openrouter',
    };

    const saved = await echoApi.saveProvider(custom, 'sk-or-v1-testkey123456');
    expect(saved.has_secret).toBe(true);
    expect(saved.secret_masked).toContain('••••••');

    const health = await echoApi.testProviderConnection('test-openrouter');
    expect(health.status).toBe('healthy');
    expect(health.latency_ms).toBeTypeOf('number');

    const models = await echoApi.discoverProviderModels('test-openrouter');
    expect(models.length).toBeGreaterThan(0);

    const disabled = await echoApi.setProviderEnabled('test-openrouter', false);
    expect(disabled.config.enabled).toBe(false);

    const usageRows = await echoApi.getProviderUsage();
    expect(usageRows.some((u) => u.provider_id === 'test-openrouter')).toBe(true);

    await expect(echoApi.deleteProvider('default-gemini')).rejects.toThrow();

    await echoApi.deleteProvider('test-openrouter');
    const afterDelete = await echoApi.listProviders();
    expect(afterDelete.some((p) => p.config.id === 'test-openrouter')).toBe(false);
  });
});
