# Picture packs

Catalogr ships with no product pictures, because they belong to their makers. A picture pack is a folder of them that you have put together for yourself. Add one with Library, then Add a picture pack, or from a terminal with the app closed:

```
catalogr --pictures ~/my-pictures
```

The pictures are copied into your library, cut to the product and no larger than 640 pixels. A drive gets its own copy of the one it uses. Adding a pack again replaces the last one.

## What goes in the folder

A SQLite file named `catalog.sqlite` with a table `images`, and the picture files it names.

| Column | Meaning |
|---|---|
| `model_number` | The maker's number for this exact product |
| `product_name` | Its name, with the maker's in it (a name with none is taken to be SanDisk's). A size after ` - ` is left off |
| `section` | `usb-flash-drives`, `external-ssd`, `memory-cards/sd-cards` or `memory-cards/microsd-cards` |
| `capacity` | Such as `64GB` or `1TB` |
| `view` | `front` is used when there is one, then `closed`, `product` and the others |
| `local_path` | The PNG, relative to the folder |

One row for each picture of each model.

## How a model is found

| Drive | How |
|---|---|
| USB stick or SSD | The words of the name it reports, and its size, against the names of its own maker's products |
| SD or microSD card | It reports nothing about its model, so it is picked from pictures of its size |
| Any | A model number typed by hand |
| Any | Picked from pictures, narrowed by maker or by typing |

When several products look different but fit, none is chosen and they are offered first.
