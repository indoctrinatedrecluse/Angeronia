import { Crown, Shield, Sparkles, UserCheck } from "lucide-solid";

export type LicenseTier = "trial" | "user" | "dev" | "admin";

export interface LicenseView {
  tier: LicenseTier;
  is_paid: boolean;
  locked: boolean;
  lock_reason?: string | null;
  status: string;
  masked_key: string;
  has_stored_key: boolean;
  username: string;
  hwid: string;
  trial_days_left: number;
  expires_at?: string | null;
  message: string;
  license_text: string;
}

interface LicenseBadgeProps {
  tier: LicenseTier;
  trialDaysLeft?: number;
  compact?: boolean;
  onClick?: () => void;
}

export function LicenseBadge(props: LicenseBadgeProps) {
  const label = () => {
    switch (props.tier) {
      case "admin":
        return "ADMIN";
      case "dev":
        return "DEV";
      case "user":
        return "USER";
      default:
        return props.compact
          ? `TRIAL ${props.trialDaysLeft ?? 60}D`
          : `TRIAL (${props.trialDaysLeft ?? 60}d)`;
    }
  };

  return (
    <button
      type="button"
      class={`license-badge tier-${props.tier} ${props.compact ? "compact" : ""}`}
      onClick={props.onClick}
      title="View or manage Angeronia License"
    >
      {props.tier === "admin" ? (
        <Crown size={12} />
      ) : props.tier === "dev" ? (
        <Sparkles size={12} />
      ) : props.tier === "user" ? (
        <UserCheck size={12} />
      ) : (
        <Shield size={12} />
      )}
      <span>{label()}</span>
    </button>
  );
}
