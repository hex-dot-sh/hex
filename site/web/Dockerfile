# The image of the pages of hex.sh (DEP4): the program `web`, static, and the
# files it reads. It has no compiler, no shell and nothing else, so a site in
# it has no Run (RUN_URL=off) unless RUN_URL names the server of Run.
#
# scripts/site-image.sh makes the folder this is built from.
FROM scratch
COPY site /site
WORKDIR /site
USER 65532:65532
ENV RUN_URL=off
EXPOSE 8080
ENTRYPOINT ["/site/web", "--port", "8080", "--preload", "--spec-dir", "spec", "--doc-json", "doc.json"]
