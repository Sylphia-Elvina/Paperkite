import type { Component } from "vue";
import {
  BookOpen,
  Castle,
  Compass,
  Crown,
  Feather,
  Flag,
  Flame,
  Gem,
  Globe,
  MapPin,
  ScrollText,
  Shield,
  Sparkles,
  Swords,
  User,
  Users,
  Wand2,
} from "@lucide/vue";

export interface EntityIconOption {
  id: string;
  label: string;
  component: Component;
}

export const ENTITY_ICON_OPTIONS: EntityIconOption[] = [
  { id: "sparkles", label: "默认", component: Sparkles },
  { id: "user", label: "人物", component: User },
  { id: "users", label: "群体", component: Users },
  { id: "crown", label: "皇室", component: Crown },
  { id: "map-pin", label: "地点", component: MapPin },
  { id: "castle", label: "城邦", component: Castle },
  { id: "flag", label: "势力", component: Flag },
  { id: "swords", label: "兵器", component: Swords },
  { id: "shield", label: "防具", component: Shield },
  { id: "wand", label: "法术", component: Wand2 },
  { id: "gem", label: "器物", component: Gem },
  { id: "flame", label: "力量", component: Flame },
  { id: "book", label: "典籍", component: BookOpen },
  { id: "scroll", label: "事件", component: ScrollText },
  { id: "globe", label: "世界", component: Globe },
  { id: "compass", label: "秘境", component: Compass },
  { id: "feather", label: "生灵", component: Feather },
];

const ICON_MAP = new Map<string, Component>(
  ENTITY_ICON_OPTIONS.map((opt) => [opt.id, opt.component]),
);

export function resolveEntityIcon(iconId?: string | null): Component {
  if (!iconId) return Sparkles;
  return ICON_MAP.get(iconId) ?? Sparkles;
}

export interface HighlightColorOption {
  token: string;
  label: string;
  swatch: string;
}

export const HIGHLIGHT_COLOR_OPTIONS: HighlightColorOption[] = [
  { token: "character", label: "靛蓝", swatch: "#6366f1" },
  { token: "location", label: "天青", swatch: "#0ea5e9" },
  { token: "faction", label: "翠绿", swatch: "#10b981" },
  { token: "artifact", label: "琥珀", swatch: "#f59e0b" },
];
