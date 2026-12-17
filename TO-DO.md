TO-DO/FIX :
 1. Add Distro Logos : SilverBlue , Kinoite , Universal Blue , Rhino Linux , MXlinux , Garuda Linux , Kali , elementary
    (until then they fall back to their parent distro's logo via ID_LIKE in os-release; tools/logo_gen.py makes new ones)
 2. Fix Modules => time , packages , uptime ...
           For  => Some Linux & BSD distros ...
 3. Windows Support (Least Priority)
 4. MacOS support   (Least Priority)
 5. Custom Zodium Project Integrations ? (if ever needed)

Done :
 - Nerd Font icons on ghostty / wezterm / kitty regardless of the active font (nerd_fonts = "auto")
 - Multiple GPU entries for some AMD GPUs (devices shared between drivers are deduplicated)
 - Cleaner CPU names
 - Colors module
 - WM/DE logos (real logos in Braille) : Hyprland , Sway , niri , i3 , bspwm , awesome , GNOME , KDE , Plasma , Xfce , Cinnamon , Pantheon
   (River , COSMIC , MangoWC , MATE , Budgie , LXQt have no logo in Simple Icons yet)
 - Built-in animations : orbit , rings , pulse , lava , donut
 - Logos : Manjaro , EndeavourOS , Pop!_OS , Zorin , Rocky , Alpine
 - Animated GIFs play in Kitty and Ghostty (the terminal loops them; zfetch exits immediately)
