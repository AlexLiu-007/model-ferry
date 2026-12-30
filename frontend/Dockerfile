FROM node:24-bookworm-slim AS build
WORKDIR /src
COPY . .
RUN npm ci
ARG VITE_GATEWAY_PUBLIC_BASE_URL=https://api.example.com
RUN npm run build:admin \
    && VITE_API_BASE_URL="" VITE_GATEWAY_PUBLIC_BASE_URL="${VITE_GATEWAY_PUBLIC_BASE_URL}" npm run build:portal

FROM nginx:1.27-alpine AS admin
COPY --from=build /src/apps/admin/dist/ /usr/share/nginx/html/
COPY nginx.conf /etc/nginx/conf.d/default.conf

FROM nginx:1.27-alpine AS portal
COPY --from=build /src/apps/portal/dist/ /usr/share/nginx/html/
COPY nginx.conf /etc/nginx/conf.d/default.conf
