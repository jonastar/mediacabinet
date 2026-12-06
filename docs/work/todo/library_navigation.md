We seem to be calling into the libraries endpoint each time we switch library? is this a react dev double rendering thing or is our design flawed?

Ideally, on page load we should already have the list of libraries loaded, so there should not be a need to fetch that sort of base info again.
