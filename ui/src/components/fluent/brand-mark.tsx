// Inline SVG rendering of MaxTokens' Concept 1 logo (Open Capacity Gauge +
// Spark — matching `tools/gen_icon.py`), used in the flyout app bar, empty
// state, and settings window so it stays razor-sharp at any display scale.

import { useId } from 'react'
import { cn } from '@/lib/utils'

export function BrandMark({ variant = 'glyph', className }: { variant?: 'glyph' | 'tile'; className?: string }) {
  const id = useId().replace(/:/g, '')
  const arcGrad = `mt-arc-${id}`
  const tileGrad = `mt-tile-${id}`

  if (variant === 'tile') {
    return (
      <svg viewBox="0 0 64 64" fill="none" aria-hidden="true" className={cn('shrink-0', className)}>
        <defs>
          <linearGradient id={tileGrad} x1="8" y1="4" x2="56" y2="62" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#262D38" />
            <stop offset="100%" stopColor="#10141B" />
          </linearGradient>
          <linearGradient id={arcGrad} x1="12" y1="50" x2="54" y2="26" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#0C63B6" />
            <stop offset="48%" stopColor="#2492F4" />
            <stop offset="100%" stopColor="#80CDFF" />
          </linearGradient>
        </defs>
        <rect x="1" y="1" width="62" height="62" rx="14.5" fill={`url(#${tileGrad})`} stroke="rgba(255,255,255,0.12)" strokeWidth="1" />
        {/* Recessed gauge track */}
        <path
          d="M 21.4 50.0 A 20 20 0 1 1 42.6 50.0"
          stroke="#26303E"
          strokeWidth="6.8"
          strokeLinecap="round"
        />
        {/* Filled capacity arc (~83%) */}
        <path
          d="M 21.4 50.0 A 20 20 0 1 1 51.7 36.5"
          stroke={`url(#${arcGrad})`}
          strokeWidth="6.8"
          strokeLinecap="round"
        />
        {/* Warm amber limit dot */}
        <circle cx="42.6" cy="50.0" r="3.5" fill="#FF7218" />
        {/* 4-point AI spark */}
        <path
          d="M32 23.8 C32.9 28.4 35.1 30.6 39.2 31.5 C35.1 32.4 32.9 34.6 32 39.2 C31.1 34.6 28.9 32.4 24.8 31.5 C28.9 30.6 31.1 28.4 32 23.8 Z"
          fill="#F4FAFF"
        />
      </svg>
    )
  }

  return (
    <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" className={cn('shrink-0', className)}>
      <defs>
        <linearGradient id={arcGrad} x1="3" y1="20" x2="22" y2="10" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#0F6CBD" />
          <stop offset="50%" stopColor="#268EEC" />
          <stop offset="100%" stopColor="#58B2FC" />
        </linearGradient>
      </defs>
      {/* Recessed remaining track */}
      <path
        d="M 7.2 20.0 A 9 9 0 1 1 16.8 20.0"
        stroke="currentColor"
        strokeOpacity="0.22"
        strokeWidth="3.3"
        strokeLinecap="round"
      />
      {/* Filled Fluent blue arc */}
      <path
        d="M 7.2 20.0 A 9 9 0 1 1 20.8 13.8"
        stroke={`url(#${arcGrad})`}
        strokeWidth="3.5"
        strokeLinecap="round"
      />
      {/* Warm amber limit dot */}
      <circle cx="16.8" cy="20.0" r="2.0" fill="#F7630C" />
      {/* 4-point AI spark */}
      <path
        d="M12 8.2 C12.5 10.4 13.6 11.5 15.6 12 C13.6 12.5 12.5 13.6 12 15.8 C11.5 13.6 10.4 12.5 8.4 12 C10.4 11.5 11.5 10.4 12 8.2 Z"
        fill="#268EEC"
      />
    </svg>
  )
}
