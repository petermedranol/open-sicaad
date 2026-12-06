#!/bin/sh
# Crea el bucket y un usuario de servicio (para Laravel) con política limitada a ese bucket. Idempotente.
set -eu
mc alias set lab http://minio:9000 "$MINIO_ROOT_USER" "$MINIO_ROOT_PASSWORD"
mc mb --ignore-existing "lab/$MINIO_BUCKET"

cat > /tmp/policy.json <<POLICY
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": ["s3:ListBucket", "s3:GetBucketLocation", "s3:ListBucketMultipartUploads"],
      "Resource": ["arn:aws:s3:::${MINIO_BUCKET}"]
    },
    {
      "Effect": "Allow",
      "Action": ["s3:GetObject", "s3:PutObject", "s3:DeleteObject", "s3:AbortMultipartUpload", "s3:ListMultipartUploadParts"],
      "Resource": ["arn:aws:s3:::${MINIO_BUCKET}/*"]
    }
  ]
}
POLICY

mc admin policy create lab open-sicaad-app-rw /tmp/policy.json
mc admin user add lab "$MINIO_APP_USER" "$MINIO_APP_PASSWORD"
mc admin policy attach lab open-sicaad-app-rw --user "$MINIO_APP_USER" || echo "policy ya asociada"
