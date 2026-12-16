import {
  Keyboard,
  Undo2,
  ArrowUpCircle,
  Braces,
  Coffee,
  Boxes,
  ChartArea,
  Check,
  FileCog,
  SlidersHorizontal,
  CircleDashed,
  Replace,
  ChevronDown as LucideChevronDown,
  ChevronRight as LucideChevronRight,
  Copy,
  Eye,
  EyeOff,
  Folder,
  FolderOpen,
  Handshake,
  HardDriveDownload,
  House,
  Link,
  Lock,
  Minus,
  NotebookText,
  Package,
  Palette,
  PencilLine,
  Plus,
  RefreshCw,
  Search,
  Settings,
  ShieldAlert,
  ShieldCheck,
  Network,
  Square,
  Trash2,
  Wrench,
  Hammer,
  Hexagon,
  Cog,
  SquareArrowOutUpRight,
  SquareTerminal,
  TriangleAlert,
  X,
  type LucideIcon,
} from "@lucide/svelte";

export type IconType = LucideIcon;

export const PlusIcon = Plus;
export const MinusIcon = Minus;
export const HomeIcon = House;
export const FolderIcon = Folder;
export const OpenFolderIcon = FolderOpen;
/** Open something in a new tab. */
export const OpenTabIcon = SquareArrowOutUpRight;
export const ChevronDown = LucideChevronDown;
export const ChevronRight = LucideChevronRight;
export const SearchIcon = Search;
export const ThemeIcon = Palette;
export const RefreshIcon = RefreshCw;
export const GearIcon = Settings;
export const CopyIcon = Copy;
export const MaximizeIcon = Square;
export const CloseIcon = X;
export const ConsoleIcon = SquareTerminal;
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
export const CheckIcon = Check;
export const ShowIcon = Eye;
export const HideIcon = EyeOff;
export const ConfigIcon = FileCog;
export const ProjectSettingsIcon = SlidersHorizontal;
export const EditIcon = PencilLine;
export const DevIcon = Wrench;
export const BuildIcon = Hammer;
export const NodeIcon = Hexagon;
export const RustIcon = Cog;
export const PhpIcon = Braces;
export const JavaIcon = Coffee;
export const ECOSYSTEM_ICONS = { node: NodeIcon, rust: RustIcon, php: PhpIcon, java: JavaIcon } as const;
export const PeerIcon = Handshake;
export const OptionalIcon = CircleDashed;
export const OverrideIcon = Replace;
export const DownloadIcon = HardDriveDownload;

/** Icons drawn smaller than 16px unless a size is given. */
export const defaultSizes = new Map<IconType, number>([[ChevronDown, 12], [ChevronRight, 12], [CloseIcon, 10]]);
