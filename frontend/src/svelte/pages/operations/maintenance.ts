import {
  Droplet,
  Flame,
  Ruler,
  Sparkles,
  Square,
  Cable,
  Wrench,
  Calendar,
  Timer,
  Cog,
  Fan,
  Zap,
  Wind,
  Thermometer,
  Layers,
  Box,
  Target,
  RefreshCw,
  Settings,
  Filter,
  CircleDot,
} from '@lucide/svelte';

// Icon mapping for maintenance types
export const iconMap: Record<string, typeof Wrench> = {
  Droplet,
  Flame,
  Ruler,
  Sparkles,
  Square,
  Cable,
  Wrench,
  Calendar,
  Timer,
  Cog,
  Fan,
  Zap,
  Wind,
  Thermometer,
  Layers,
  Box,
  Target,
  RefreshCw,
  Settings,
  Filter,
  CircleDot,
};

export function getIcon(iconName: string | null) {
  if (!iconName) return Wrench;
  return Object.hasOwn(iconMap, iconName) ? iconMap[iconName] : Wrench;
}

export type TFunction = (key: string, options?: Record<string, unknown>) => string;

export function formatDuration(value: number, type: 'hours' | 'days', t?: TFunction): string {
  if (type === 'days') {
    if (value < 1) return t ? t('common.today') : 'Today';
    if (value === 1) return t ? t('maintenance.day') : '1 day';
    if (value < 7) {
      const days = Math.round(value);
      return t ? t('maintenance.days', { count: days }) : `${days} days`;
    }
    // Show weeks for anything under 6 months for better precision
    if (value < 180) {
      const weeks = Math.round(value / 7);
      if (weeks === 1) return t ? t('maintenance.week') : '1 week';
      return t ? t('maintenance.weeks', { count: weeks }) : `${weeks} weeks`;
    }
    // 6+ months show as months
    const months = Math.round(value / 30);
    if (months === 1) return t ? t('maintenance.month') : '1 month';
    return t ? t('maintenance.months', { count: months }) : `${months} months`;
  } else {
    // Print hours - convert to readable units
    if (value < 1) return `${Math.round(value * 60)}m`;
    if (value < 24) return `${value < 10 ? value.toFixed(1) : Math.round(value)}h`;
    // 24+ hours: show as days of print time
    const days = value / 24;
    if (days < 7) return `${days < 2 ? days.toFixed(1) : Math.round(days)}d`;
    // 7+ days: show as weeks of print time
    const weeks = days / 7;
    if (weeks < 12) return `${weeks < 2 ? weeks.toFixed(1) : Math.round(weeks)}w`;
    // 12+ weeks: show as months of print time
    return `${Math.round(weeks / 4)}mo`;
  }
}

export function formatIntervalLabel(value: number, type: 'hours' | 'days', t?: TFunction): string {
  if (type === 'days') {
    if (value === 1) return t ? t('maintenance.day') : '1 day';
    if (value === 7) return t ? t('maintenance.week') : '1 week';
    if (value === 14) return t ? t('maintenance.weeks', { count: 2 }) : '2 weeks';
    if (value === 30) return t ? t('maintenance.month') : '1 month';
    if (value === 60) return t ? t('maintenance.months', { count: 2 }) : '2 months';
    if (value === 90) return t ? t('maintenance.months', { count: 3 }) : '3 months';
    if (value === 180) return t ? t('maintenance.months', { count: 6 }) : '6 months';
    if (value === 365) return t ? t('maintenance.year') : '1 year';
    return t ? t('maintenance.days', { count: value }) : `${value} days`;
  }
  return `${value}h`;
}
