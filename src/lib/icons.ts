import { CheckIcon, ChevronDown, ChevronRight, CloseIcon, ConsoleIcon, CopyIcon, GearIcon, HomeIcon, InfoIcon, MaximizeIcon, MinusIcon, PlusIcon, ProjectSettingsIcon, RefreshIcon } from "uifussel/lib/icons";
import {
  Keyboard,
  Cog,
  Coffee,
  Undo2,
  ArrowUpCircle,
  Braces,
  Boxes,
  ChartArea,
  FileCog,
  CircleDashed,
  Replace,
  Eye,
  EyeOff,
  Folder,
  FolderOpen,
  Handshake,
  HardDriveDownload,
  Link,
  Lock,
  NotebookText,
  Package,
  Palette,
  PencilLine,
  Search,
  ShieldAlert,
  ShieldCheck,
  Network,
  Trash2,
  Wrench,
  Hammer,
  Hexagon,
  SquareArrowOutUpRight,
  TriangleAlert,
} from "@lucide/svelte";
import KotlinIcon from "../components/icons/KotlinIcon.svelte";

export type { IconType } from "uifussel/lib/icons";
export { CheckIcon, ChevronDown, ChevronRight, CloseIcon, ConsoleIcon, CopyIcon, GearIcon, HomeIcon, InfoIcon, MaximizeIcon, MinusIcon, PlusIcon, ProjectSettingsIcon, RefreshIcon };

export const FolderIcon = Folder;
export const OpenFolderIcon = FolderOpen;
/** Open something in a new tab. */
export const OpenTabIcon = SquareArrowOutUpRight;
export const SearchIcon = Search;
export const ThemeIcon = Palette;
export const TrustIcon = ShieldCheck;
/** Restricted mode: package manager commands are blocked. */
export const LockIcon = Lock;
export const WarnIcon = TriangleAlert;
export const KeyboardIcon = Keyboard;
export const UndoIcon = Undo2;
export const PackageIcon = Package;
export const WorkspacesIcon = Boxes;
export const LinkIcon = Link;
export const NotesIcon = NotebookText;
export const UpdateIcon = ArrowUpCircle;
export const RemoveIcon = Trash2;
export const SizesIcon = ChartArea;
export const AuditIcon = ShieldAlert;
export const DependenciesIcon = Network;
export const ShowIcon = Eye;
export const HideIcon = EyeOff;
export const ConfigIcon = FileCog;
export const EditIcon = PencilLine;
export const DevIcon = Wrench;
export const BuildIcon = Hammer;
export const NodeIcon = Hexagon;
export const RustIcon = Cog;
export const PhpIcon = Braces;
export const JavaIcon = Coffee;
export { KotlinIcon };
export const ECOSYSTEM_ICONS = { node: NodeIcon, rust: RustIcon, php: PhpIcon, java: JavaIcon, kotlin: KotlinIcon } as const;
export const PeerIcon = Handshake;
export const OptionalIcon = CircleDashed;
export const OverrideIcon = Replace;
export const DownloadIcon = HardDriveDownload;
