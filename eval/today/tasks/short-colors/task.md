Palettes may also use short colours with three digits. Each digit counts twice, so `#f80` means `#ff8800`. Capital letters work as before.

`parse` should accept both forms. Everything else that is not a colour is still a bad line. `format` keeps writing six digits.
