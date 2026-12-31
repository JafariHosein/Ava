import type { Icon } from "lucide-react";
import {
  FlaskConical,
  History,
  Info,
  Keyboard,
  LayoutTemplate,
  Mic,
} from "lucide-react";
import type { TabId } from "../lib/types";

interface NavItem {
  id: TabId;
  label: string;
  icon: Icon;
}

const NAV_ITEMS: NavItem[] = [
  { id: "hotkey", label: "میانبر و تایپ", icon: Keyboard },
  { id: "overlay", label: "پنل شناور", icon: LayoutTemplate },
  { id: "microphone", label: "میکروفون", icon: Mic },
  { id: "history", label: "تاریخچه", icon: History },
  { id: "lab", label: "تست تبدیل", icon: FlaskConical },
  { id: "about", label: "درباره و آپدیت", icon: Info },
];

interface SidebarProps {
  tab: TabId;
  onTabChange: (tab: TabId) => void;
  updateAvailable: boolean;
}

/**
 * Tablet-style icon rail on the right edge: the six section icons sit in the vertical middle,
 * each its own rounded tile with a gap in between. Labels appear as tooltips on hover/focus.
 */
export function Sidebar({ tab, onTabChange, updateAvailable }: SidebarProps) {
  return (
    <aside className="rail">
      <nav className="rail-nav" aria-label="بخش‌های تنظیمات">
        {NAV_ITEMS.map((item) => {
          const ItemIcon = item.icon;
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              className={`rail-btn ${active ? "is-active" : ""}`}
              aria-current={active ? "page" : undefined}
              aria-label={item.label}
              data-tip={item.label}
              onClick={() => onTabChange(item.id)}
            >
              <ItemIcon size={19} strokeWidth={1.8} />
              {item.id === "about" && updateAvailable ? (
                <span className="rail-badge" aria-hidden="true" />
              ) : null}
            </button>
          );
        })}
      </nav>
    </aside>
  );
}
