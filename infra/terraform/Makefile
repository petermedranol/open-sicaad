# Targets tf-* (el Makefile raíz puede incluirlos o delegar aquí: make -C infra/terraform tf-plan).
# Todo corre en Docker; nada se instala en el host.
ENV ?= lab
TOFU_IMAGE   ?= ghcr.io/opentofu/opentofu:1.10.6
TFLINT_IMAGE ?= ghcr.io/terraform-linters/tflint:v0.59.1

TF_DIR := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
TOFU   := docker run --rm -u $$(id -u):$$(id -g) -v $(TF_DIR):/work -w /work \
          -e HCLOUD_TOKEN -e CLOUDFLARE_API_TOKEN -e TF_IN_AUTOMATION=1 $(TOFU_IMAGE)
TFLINT := docker run --rm -v $(TF_DIR):/work -w /work $(TFLINT_IMAGE)
VARFILE := -var-file=envs/$(ENV).tfvars

.PHONY: tf-init tf-fmt tf-validate tf-lint tf-plan tf-apply tf-destroy

tf-init:
	$(TOFU) init

tf-fmt:
	$(TOFU) fmt -check -recursive -diff

tf-validate:
	$(TOFU) init -backend=false
	$(TOFU) validate

tf-lint:
	$(TFLINT) --init
	$(TFLINT)

tf-plan:
	@test -n "$$HCLOUD_TOKEN" || { echo "Falta HCLOUD_TOKEN"; exit 1; }
	$(TOFU) plan $(VARFILE)

tf-apply:
	@test -n "$$HCLOUD_TOKEN" || { echo "Falta HCLOUD_TOKEN"; exit 1; }
	$(TOFU) apply $(VARFILE)

tf-destroy:
	@test -n "$$HCLOUD_TOKEN" || { echo "Falta HCLOUD_TOKEN"; exit 1; }
	$(TOFU) destroy $(VARFILE)
