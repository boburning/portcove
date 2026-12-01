import { Switch as SwitchPrimitive } from "@base-ui/react/switch";
import { cn } from "cn";
import { controlClassName, controlFocus } from "./control-style";

/**
 * An immediate on/off choice for one item, such as turning a mod on in a setup.
 * On uses the selection color (never a filled success color); the thumb
 * position carries the state without color.
 */
export function Switch({ className, ...props }: SwitchPrimitive.Root.Props) {
  return (
    <SwitchPrimitive.Root
      {...props}
      data-slot="switch"
      className={controlClassName(
        cn(
          "group/switch relative inline-flex h-6 w-10 shrink-0 items-center rounded-full border border-pc-input bg-pc-surface-muted p-0.5 transition-colors duration-(--duration-normal) ease-(--ease-standard) disabled:opacity-60 data-checked:border-pc-selection-foreground data-checked:bg-pc-selection motion-reduce:transition-none",
          controlFocus,
        ),
        className,
      )}
    >
      <SwitchPrimitive.Thumb className="block size-4 rounded-full bg-pc-muted-foreground shadow-sm transition-transform duration-(--duration-normal) ease-(--ease-standard) group-data-checked/switch:translate-x-4 group-data-checked/switch:bg-pc-selection-foreground motion-reduce:transition-none rtl:group-data-checked/switch:-translate-x-4 forced-colors:border forced-colors:border-[CanvasText] forced-colors:group-data-checked/switch:bg-[Highlight]" />
    </SwitchPrimitive.Root>
  );
}
