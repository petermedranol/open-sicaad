import {
  lucideShieldAlert, lucideKey,
  lucideEllipsisVertical, lucideChevronLeft, lucideArrowUp, lucideArrowDown, lucideArrowUpDown, lucideHistory, lucideInbox, lucideCircleOff, lucideClock, lucidePlus, lucidePencil, lucideRotateCw, lucideSearchX,
  lucideBell, lucideBookOpen, lucideBuilding, lucideCalendar, lucideChartColumn, lucideCircle, lucideClipboardList, lucideDatabase, lucideGraduationCap, lucideHome, lucideLayers, lucideSearch, lucideUserCog,
  lucideArrowLeft, lucideBuilding2, lucideCheck, lucideChevronDown, lucideChevronRight, lucideCircleAlert,
  lucideCircleCheck, lucideCopy, lucideDownload, lucideEye, lucideEyeOff, lucideFileText, lucideFolder,
  lucideHouse, lucideInfo, lucideKeyRound, lucideLayoutDashboard, lucideLoaderCircle, lucideLock, lucideLogOut,
  lucideMail, lucideMenu, lucideMonitor, lucideMoon, lucidePanelLeft, lucideRefreshCw, lucideSchool,
  lucideSettings, lucideShield, lucideShieldCheck, lucideSmartphone, lucideSun, lucideTrash2, lucideTriangleAlert,
  lucideUser, lucideUsers, lucideX,
} from '@ng-icons/lucide';

export const APP_ICONS = {
  lucideShieldAlert, lucideKey,
  lucideEllipsisVertical, lucideChevronLeft, lucideArrowUp, lucideArrowDown, lucideArrowUpDown, lucideHistory, lucideInbox, lucideCircleOff, lucideClock, lucidePlus, lucidePencil, lucideRotateCw, lucideSearchX,
  lucideBell, lucideBookOpen, lucideBuilding, lucideCalendar, lucideChartColumn, lucideCircle, lucideClipboardList, lucideDatabase, lucideGraduationCap, lucideHome, lucideLayers, lucideSearch, lucideUserCog,
  lucideArrowLeft, lucideBuilding2, lucideCheck, lucideChevronDown, lucideChevronRight, lucideCircleAlert,
  lucideCircleCheck, lucideCopy, lucideDownload, lucideEye, lucideEyeOff, lucideFileText, lucideFolder,
  lucideHouse, lucideInfo, lucideKeyRound, lucideLayoutDashboard, lucideLoaderCircle, lucideLock, lucideLogOut,
  lucideMail, lucideMenu, lucideMonitor, lucideMoon, lucidePanelLeft, lucideRefreshCw, lucideSchool,
  lucideSettings, lucideShield, lucideShieldCheck, lucideSmartphone, lucideSun, lucideTrash2, lucideTriangleAlert,
  lucideUser, lucideUsers, lucideX,
};

/** Nombres que manda el backend y no coinciden 1:1 con lucide. */
const ALIASES: Record<string, string> = { dashboard: 'layout-dashboard', config: 'settings', cog: 'settings', security: 'shield-check', chart: 'chart-column', school: 'school' };

/** 'layout-dashboard' → 'lucideLayoutDashboard'; si no está registrado, ícono neutro (círculo). */
export function lucideName(icon: string | null | undefined): string {
  if (!icon) return 'lucideCircle';
  const key = icon.trim().toLowerCase();
  const base = ALIASES[key] ?? key;
  const name = 'lucide' + base.split(/[-_ ]/).map((p) => p.charAt(0).toUpperCase() + p.slice(1)).join('');
  return name in APP_ICONS ? name : 'lucideCircle';
}
