import { ChevronDown } from 'lucide-react'
import { useSetCategory } from '@/api/queries'
import { Menu, MenuContent, MenuGroup, MenuGroupLabel, MenuRadioGroup, MenuRadioItem, MenuTrigger } from '@/components/ui/menu'
import { toast } from '@/components/ui/toast'

export const CATEGORIES = [
  'Dining',
  'Groceries',
  'Shopping',
  'Electronics',
  'Travel',
  'Transport',
  'Fuel',
  'Utilities',
  'Health',
  'Entertainment',
  'Software',
  'EMI',
  'Charges',
  'Other',
] as const

/**
 * The merchant's name as a button. Choosing a category applies it to every past and future row of
 * that merchant.
 */
export function CategoryMenu({ merchant, category, categories = CATEGORIES }: { merchant: string; category: string; categories?: readonly string[] }) {
  const setCategory = useSetCategory()
  const options = categories.includes(category) ? categories : [category, ...categories]
  return (
    <Menu>
      <MenuTrigger
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.stopPropagation()}
        aria-label={`${merchant}, category ${category}. Change category`}
        className="-mx-1.5 inline-flex max-w-full items-center gap-1 rounded-sm px-1.5 py-0.5 font-medium outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring data-open:bg-accent"
      >
        <span className="truncate">{merchant}</span>
        <ChevronDown aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
      </MenuTrigger>
      <MenuContent className="w-52" onClick={(e) => e.stopPropagation()}>
        <MenuGroup>
          <MenuGroupLabel>Category for every {merchant} row</MenuGroupLabel>
          <MenuRadioGroup
            value={category}
            onValueChange={(next: string) => {
              if (next === category) return
              setCategory.mutate(
                { merchant, category: next },
                {
                  onSuccess: ({ updated }) =>
                    toast.success(`${merchant} is now ${next}`, { description: `${updated} ${updated === 1 ? 'row' : 'rows'} updated.` }),
                  onError: (error) => toast.error(`Could not recategorize ${merchant}`, { description: error.message }),
                },
              )
            }}
          >
            {options.map((c) => (
              <MenuRadioItem key={c} value={c} closeOnSelect>
                {c}
              </MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuGroup>
      </MenuContent>
    </Menu>
  )
}
