# Picture packs

Product pictures belong to their makers, so none are in this repository or in the installers. The released app downloads a list of models and their pictures' names when it opens, then each picture the first time it is shown or given to a drive, and keeps it. If you make some of these products and want yours left out, open an issue.

You can use your own instead. A picture pack is a folder of pictures that you have put together. Add one with Library, then Add a picture pack, or from a terminal with the app closed:

```
catalogr --pictures ~/my-pictures
```

The pictures are copied into your library, cut to the product and no larger than 640 pixels. A drive gets its own copy of the one it uses. Adding a pack again replaces the last one. A pack you add is never replaced by a downloaded one.

## Serving a set

The set the app downloads is a library's `models` folder on a web server: `models.json` and the pictures it names, as plain files. To publish one, add your pack to a library and copy that folder to the server.

Any web server can do it. So can `catalogr-server`, which needs no pairing for this and only reads. The download from Releases has a `catalogr-pictures.service` for it, listening on port 8447 and expecting the folder at `/var/lib/catalogr-pictures/models`. Put HTTPS in front of it.

A build asks the address in `CATALOGR_PICTURES_URL`, set when it is compiled or when it starts. Without one it asks nowhere, which is the case for a build of your own. Releases take it from the repository variable of the same name.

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
