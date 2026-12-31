Palettes may also use short colours with three digits. Each digit counts twice, so `#f80` means `#ff8800`. Capital letters work as before.

`parse` should accept both forms. Keep skipping blank lines and lines starting with `;`, rejecting invalid lines and adding each colour only once. `format` keeps writing six digits.
