-- CreateTable
CREATE TABLE "DumasComplaint" (
    "id" TEXT NOT NULL,
    "date" TIMESTAMP(3) NOT NULL,
    "title" TEXT NOT NULL,
    "body" TEXT NOT NULL,
    "category" TEXT NOT NULL DEFAULT 'LAINNYA',
    "status" TEXT NOT NULL DEFAULT 'BARU',
    "reporterName" TEXT NOT NULL,
    "reporterPhone" TEXT,
    "followUpNote" TEXT,
    "studentId" TEXT,
    "pdfStorageKey" TEXT,
    "pdfOriginalName" TEXT,
    "pdfSize" INTEGER,
    "active" BOOLEAN NOT NULL DEFAULT true,
    "createdById" TEXT NOT NULL,
    "updatedById" TEXT,
    "createdAt" TIMESTAMP(3) NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" TIMESTAMP(3) NOT NULL,

    CONSTRAINT "DumasComplaint_pkey" PRIMARY KEY ("id")
);

-- CreateIndex
CREATE INDEX "DumasComplaint_date_idx" ON "DumasComplaint"("date");

-- CreateIndex
CREATE INDEX "DumasComplaint_category_idx" ON "DumasComplaint"("category");

-- CreateIndex
CREATE INDEX "DumasComplaint_status_idx" ON "DumasComplaint"("status");

-- CreateIndex
CREATE INDEX "DumasComplaint_active_idx" ON "DumasComplaint"("active");

-- CreateIndex
CREATE INDEX "DumasComplaint_createdById_createdAt_idx" ON "DumasComplaint"("createdById", "createdAt");

-- CreateIndex
CREATE INDEX "DumasComplaint_studentId_date_idx" ON "DumasComplaint"("studentId", "date");

-- AddForeignKey
ALTER TABLE "DumasComplaint" ADD CONSTRAINT "DumasComplaint_studentId_fkey" FOREIGN KEY ("studentId") REFERENCES "User"("id") ON DELETE SET NULL ON UPDATE CASCADE;

-- AddForeignKey
ALTER TABLE "DumasComplaint" ADD CONSTRAINT "DumasComplaint_createdById_fkey" FOREIGN KEY ("createdById") REFERENCES "User"("id") ON DELETE RESTRICT ON UPDATE CASCADE;

-- AddForeignKey
ALTER TABLE "DumasComplaint" ADD CONSTRAINT "DumasComplaint_updatedById_fkey" FOREIGN KEY ("updatedById") REFERENCES "User"("id") ON DELETE SET NULL ON UPDATE CASCADE;
