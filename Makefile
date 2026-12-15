SHELL := /bin/sh
CARGO ?= cargo
DOCKER ?= docker
CONTAINER_TAG ?= ldlt-theseus-dev

.PHONY: help check test test-release example lint fmt fmt-check clippy container package clean

help:
	@printf '%s\n' \
	  '  make check        test + lint' \
	  '  make test         debug tests' \
	  '  make test-release optimized tests' \
	  '  make example      run the host replay example' \
	  '  make lint         fmt check + clippy -D warnings' \
	  '  make fmt          format sources' \
	  '  make fmt-check    verify formatting' \
	  '  make clippy       clippy with warnings denied' \
	  '  make container    build and test the development container' \
	  '  make package      package list + verification' \
	  '  make clean        remove build artifacts'

check: test lint

test:
	$(CARGO) test

test-release:
	$(CARGO) test --release

example:
	$(CARGO) run --example maze_replay

lint: fmt-check clippy

fmt:
	$(CARGO) fmt

fmt-check:
	$(CARGO) fmt --check

clippy:
	$(CARGO) clippy --all-targets -- -D warnings

container:
	$(DOCKER) build -t $(CONTAINER_TAG) .
	$(DOCKER) run --rm $(CONTAINER_TAG)

package:
	$(CARGO) package --list
	$(CARGO) package

clean:
	$(CARGO) clean
