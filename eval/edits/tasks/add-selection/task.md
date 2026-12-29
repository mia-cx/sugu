Add a module `selection` for moving part of an image. A selection owns pixels that were lifted out of an image. Other modules must not be able to read, change or fill in its fields, only use these functions:

{api}

- `lift` takes the pixels of a rectangle out of `image`. What it leaves behind is transparent black (0, 0, 0, 0). The rectangle always lies inside the image.
- `mirror` flips the lifted pixels left to right.
- `area` is the number of pixels held.
- `drop` puts the pixels back with their top left corner at `x`, `y`, replacing what is there. Parts outside the image are lost. The selection cannot be used afterwards.
