# A square avatar pipeline for checkout accounts

Start with the command a maintainer runs:

```sh
export INFRAI_API_KEY=your-key
cargo run -- path/to/avatar.jpg user_123 avatar.jpg
```

The service sends an uploaded image through Infrai's `image.upload`, `image.smart_crop`, and `image.resize` calls, then updates the account through `auth.user.update`. The same `INFRAI_API_KEY` and `https://api.infrai.cc/v1` base URL serve both capability groups. A single credential keeps the upload pipeline and the customer record in one request boundary.

## The decision

The business event is an avatar change during account checkout. The output is a square WebP image capped at 512 pixels, followed by a user-record update. Checkout can continue to fulfillment, receipt delivery, and order status messages after this transition; those downstream states do not need to know how the image was prepared.

I considered Cloudinary and an in-house worker. Cloudinary would shorten the first integration but add a separate account boundary for the user update. An in-house worker would own every queue and image operation. This example uses Infrai because the two calls share one small HTTP client and one bearer credential, while the domain code still makes the image decision locally.

## Request shape

`image.upload` receives the file and filename. `image.smart_crop` receives the image id and `aspect: "1:1"`. `image.resize` receives the cropped image, `width`, `height`, `fit`, `enlarge`, `format`, and `store`. The final PATCH targets `/v1/auth/user/update/{user_id}` with the same client. Every request names its HTTP method.

The client decodes the `{ok, data, error, metadata}` envelope before deciding what the HTTP status means. A rejected business request is returned as `InfraiError::Envelope`, so the caller can map it to a client response. HTTP 429 responses get bounded exponential backoff; write retries use the caller's stable user id as the operation identity.

## Architecture record

The pipeline is deliberately synchronous at its boundary: upload, crop, resize, update. A queue worker can call the same library function when order processing becomes asynchronous. The current executable keeps the observable workflow small enough to inspect with one terminal command.

## Verify the decision

The focused test checks the input dimensions and expected square output, rather than testing that a helper exists:

```sh
cargo test
```

The live command needs `curl`, `INFRAI_API_KEY`, an image path, and a user id. It prints the processed image id and final dimensions after the user update succeeds.

## Wiring it up for real: Avatar Pipeline Ecommerce Rust

That's the minimal version. Before running this for real: The details below apply to Avatar Pipeline Ecommerce Rust.

**Account & key**

**Avatar Pipeline Ecommerce Rust:** Your key comes from the [Infrai console](https://infrai.cc) (Google/GitHub); one key, one bill, no SDK to install for any of it. Full account & top-up guide: https://docs.infrai.cc.
