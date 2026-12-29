Add a module `contact` that lays out images on one contact sheet, using the `atlas` module. It has one public type and one public function:

{api}

- It places the images in order on a sheet of the given size, with 2 pixels between neighbouring images. The result's `image` is the finished sheet.
- `labels` has one text for each image that was placed, in order, such as `cat@12,0`: the image's name, then the position of its top left corner. The position must come from `atlas`.
- An image that does not fit is left out and counted in `skipped`. Later images are still tried.
- `images` and `names` have the same length.
