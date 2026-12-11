// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/** @type {import('tailwindcss').Config} */
export default {
  darkMode: ["class"],
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        // § futuristic: deep void space, plasma accents, holographic highlights.
        void: {
          950: "#05070B",
          900: "#070A10",
          850: "#0A0E16",
          800: "#0E131D",
          750: "#131926",
          700: "#1A2130",
          600: "#242D40",
          500: "#333E55",
        },
        graphite: {
          900: "#0E1116",
          850: "#11161D",
          800: "#161B22",
          750: "#1A2029",
          700: "#1F2630",
          600: "#2A323E",
          500: "#3A4453",
        },
        // Primary plasma: electric cyan-teal (the "office of the future" signal).
        plasma: {
          50: "#E6FFFB",
          100: "#B8FFF4",
          300: "#5CFFE4",
          400: "#2FF5D6",
          500: "#00E5C0",
          600: "#00BFA3",
          700: "#009480",
        },
        // Amber kept for merges / new / manual mode (§9.2).
        amber: {
          DEFAULT: "#FFB020",
          50: "#FFF6E5",
          100: "#FFE9BF",
          300: "#FFD166",
          400: "#FFC03D",
          500: "#FFB020",
          600: "#E89A14",
          700: "#C07C0A",
        },
        neon: {
          DEFAULT: "#4C8DFF",
          400: "#6FA3FF",
          500: "#4C8DFF",
          600: "#2F6FE0",
        },
        // Magenta for semantic/agency states.
        flux: {
          300: "#FF8AE2",
          400: "#FF5CD4",
          500: "#E92DB8",
          600: "#B81F8F",
        },
        archive: {
          100: "#8B95A5",
          200: "#6B7686",
          300: "#525C6B",
          400: "#3D4553",
        },
        danger: {
          400: "#FF6B6B",
          500: "#F04545",
          600: "#C93434",
        },
        success: {
          400: "#3DDC97",
          500: "#20B87A",
        },
      },
      fontFamily: {
        sans: ["Inter", "system-ui", "-apple-system", "Segoe UI", "sans-serif"],
        mono: ["JetBrains Mono", "ui-monospace", "SFMono-Regular", "monospace"],
      },
      fontSize: {
        // §9.1 — 12/13/14/16/20/28
        xs: ["12px", { lineHeight: "1.4" }],
        sm: ["13px", { lineHeight: "1.4" }],
        base: ["14px", { lineHeight: "1.4" }],
        lg: ["16px", { lineHeight: "1.4" }],
        xl: ["20px", { lineHeight: "1.4" }],
        "2xl": ["28px", { lineHeight: "1.25" }],
      },
      borderRadius: {
        card: "14px",
        control: "10px",
      },
      boxShadow: {
        glass: "0 8px 32px rgba(0,0,0,0.45), inset 0 1px 0 rgba(255,255,255,0.04)",
        "amber-glow": "0 0 12px rgba(255,176,32,0.45)",
        "amber-strong": "0 0 22px rgba(255,176,32,0.55)",
        "plasma-glow": "0 0 14px rgba(0,229,192,0.42)",
        "plasma-strong": "0 0 28px rgba(0,229,192,0.55)",
        "flux-glow": "0 0 16px rgba(255,92,212,0.40)",
        "inner-holo": "inset 0 1px 0 rgba(0,229,192,0.10), inset 0 0 32px rgba(0,229,192,0.04)",
        lift: "0 12px 40px rgba(0,0,0,0.55)",
        deck: "0 1px 0 rgba(255,255,255,0.04) inset, 0 18px 48px -12px rgba(0,0,0,0.9)",
      },
      backdropBlur: {
        glass: "16px",
        holo: "24px",
      },
      keyframes: {
        "amber-pulse": {
          "0%, 100%": { boxShadow: "0 0 0 0 rgba(255,176,32,0.45)" },
          "50%": { boxShadow: "0 0 0 8px rgba(255,176,32,0)" },
        },
        "plasma-pulse": {
          "0%, 100%": { boxShadow: "0 0 0 0 rgba(0,229,192,0.50)" },
          "50%": { boxShadow: "0 0 0 9px rgba(0,229,192,0)" },
        },
        "row-flash": {
          "0%": { backgroundColor: "rgba(255,176,32,0.14)" },
          "100%": { backgroundColor: "transparent" },
        },
        "fade-up": {
          "0%": { opacity: "0", transform: "translateY(6px)" },
          "100%": { opacity: "1", transform: "translateY(0)" },
        },
        shimmer: {
          "0%": { backgroundPosition: "-400px 0" },
          "100%": { backgroundPosition: "400px 0" },
        },
        // Futuristic: slow scanline sweeping an office card / director core.
        scan: {
          "0%": { transform: "translateY(-100%)", opacity: "0" },
          "12%": { opacity: "0.55" },
          "88%": { opacity: "0.55" },
          "100%": { transform: "translateY(400%)", opacity: "0" },
        },
        "spin-slow": {
          "0%": { transform: "rotate(0deg)" },
          "100%": { transform: "rotate(360deg)" },
        },
        "spin-reverse": {
          "0%": { transform: "rotate(360deg)" },
          "100%": { transform: "rotate(0deg)" },
        },
        "data-flow": {
          "0%": { strokeDashoffset: "24" },
          "100%": { strokeDashoffset: "0" },
        },
        "core-breathe": {
          "0%, 100%": { transform: "scale(1)", opacity: "0.85" },
          "50%": { transform: "scale(1.045)", opacity: "1" },
        },
        float: {
          "0%, 100%": { transform: "translateY(0)" },
          "50%": { transform: "translateY(-3px)" },
        },
        "ticker": {
          "0%": { transform: "translateX(0)" },
          "100%": { transform: "translateX(-50%)" },
        },
      },
      animation: {
        "amber-pulse": "amber-pulse 2.4s ease-in-out infinite",
        "plasma-pulse": "plasma-pulse 2.6s ease-in-out infinite",
        "row-flash": "row-flash 1.6s ease-out",
        "fade-up": "fade-up 0.28s cubic-bezier(0.16, 1, 0.3, 1)",
        shimmer: "shimmer 1.6s linear infinite",
        scan: "scan 4.5s ease-in-out infinite",
        "spin-slow": "spin-slow 18s linear infinite",
        "spin-reverse": "spin-reverse 26s linear infinite",
        "core-breathe": "core-breathe 3.6s ease-in-out infinite",
        float: "float 5s ease-in-out infinite",
        ticker: "ticker 28s linear infinite",
      },
    },
  },
  plugins: [],
};
