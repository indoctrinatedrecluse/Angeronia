import { createSignal, For, onCleanup, onMount, Show } from "solid-js";

export interface MenuAction {
  label: string;
  shortcut?: string;
  divider?: boolean;
  run?: () => void;
}

export interface MenuCategory {
  id: string;
  label: string;
  items: MenuAction[];
}

interface MenuBarProps {
  menus: MenuCategory[];
}

export function MenuBar(props: MenuBarProps) {
  const [openMenu, setOpenMenu] = createSignal<string | null>(null);
  let barRef: HTMLDivElement | undefined;

  onMount(() => {
    const onDocClick = (e: MouseEvent) => {
      if (barRef && !barRef.contains(e.target as Node)) {
        setOpenMenu(null);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    onCleanup(() => document.removeEventListener("mousedown", onDocClick));
  });

  return (
    <nav class="imperial-menubar" ref={barRef} aria-label="Main Menu">
      <For each={props.menus}>
        {(menu) => {
          const isOpen = () => openMenu() === menu.id;
          return (
            <div class="menu-wrapper">
              <button
                type="button"
                class={`menu-trigger ${isOpen() ? "open" : ""}`}
                onClick={() => setOpenMenu(isOpen() ? null : menu.id)}
                onMouseEnter={() => {
                  if (openMenu() !== null) setOpenMenu(menu.id);
                }}
              >
                {menu.label}
              </button>

              <Show when={isOpen()}>
                <div class="menu-dropdown">
                  <For each={menu.items}>
                    {(item) =>
                      item.divider ? (
                        <div class="menu-divider" />
                      ) : (
                        <button
                          type="button"
                          class="menu-item"
                          onClick={() => {
                            setOpenMenu(null);
                            item.run?.();
                          }}
                        >
                          <span>{item.label}</span>
                          <Show when={item.shortcut}>
                            <span class="menu-shortcut">{item.shortcut}</span>
                          </Show>
                        </button>
                      )
                    }
                  </For>
                </div>
              </Show>
            </div>
          );
        }}
      </For>
    </nav>
  );
}
