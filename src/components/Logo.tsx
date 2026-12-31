interface LogoMarkProps {
  size?: number;
  className?: string;
}

/** Flat cobalt tile with a five-bar voice mark. Shared by the sidebar, boot and about views. */
export function LogoMark({ size = 24, className }: LogoMarkProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
    >
      <rect width="32" height="32" rx="8" fill="#3F7FFF" />
      <rect x="6.4" y="12.6" width="2.8" height="6.8" rx="1.4" fill="#FFFFFF" opacity="0.82" />
      <rect x="11.3" y="9.4" width="2.8" height="13.2" rx="1.4" fill="#FFFFFF" />
      <rect x="16.2" y="6.4" width="2.8" height="19.2" rx="1.4" fill="#FFFFFF" />
      <rect x="21.1" y="9.4" width="2.8" height="13.2" rx="1.4" fill="#FFFFFF" opacity="0.92" />
      <rect x="26" y="12.6" width="2.8" height="6.8" rx="1.4" fill="#FFFFFF" opacity="0.82" />
    </svg>
  );
}
