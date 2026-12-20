import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AnomalyPage, AuditPage, DevicesPage, DumasPage, PrincipalDashboard } from './pages/admin/AdminPages.jsx';
import { MyAttendancePage } from './pages/siswa/MyAttendancePage.jsx';
import SIAB2PreviewLanding from './pages/SIAB2PreviewLanding';
import { ToastHost } from './ui';
import stylesCss from '../styles.css?raw';

function stubEmptyFetch(extraHandler?: (url: string, method: string) => Response | null) {
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init: RequestInit = {}) => {
    const url = String(input);
    const method = String(init.method || 'GET').toUpperCase();
    if (extraHandler) {
      const handled = extraHandler(url, method);
      if (handled) return handled;
    }
    return new Response(JSON.stringify({ items: [], meta: { page: 1, limit: 50, total: 0, totalPages: 1 } }), {
      status: 200,
      headers: { 'content-type': 'application/json' }
    });
  });
  vi.stubGlobal('fetch', fetchMock);
  return fetchMock;
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('SIAB2 QA remediation regression guards', () => {
  it('provides accessible aria-labels on /admin/anomaly filter dropdowns', async () => {
    stubEmptyFetch();
    render(<AnomalyPage notify={vi.fn()} />);

    expect(await screen.findByLabelText('Filter status masalah')).toBeInTheDocument();
    expect(screen.getByLabelText('Filter tipe masalah')).toBeInTheDocument();
  });

  it('provides accessible aria-label on /admin/audit module filter dropdown', async () => {
    stubEmptyFetch();
    render(<AuditPage />);

    expect(await screen.findByLabelText('Filter modul riwayat')).toBeInTheDocument();
  });

  it('keeps /admin/devices copy consistent on 3 HP Reader without legacy 4 HP Reader label', async () => {
    stubEmptyFetch();
    render(<DevicesPage notify={vi.fn()} />);

    expect(await screen.findByRole('button', { name: 'Aktivasi 3 HP Reader' })).toBeInTheDocument();
    expect(screen.queryByText(/Aktivasi 4 HP Reader/i)).not.toBeInTheDocument();
  });

  it('renders DUMAS StatusPill, delete icon button, and inline role=alert validation on empty submit', async () => {
    const fetchMock = stubEmptyFetch((url, method) => {
      if (method === 'GET' && url.includes('/dumas-complaints')) {
        return new Response(JSON.stringify({
          items: [{
            id: 'dumas-guard-1',
            title: 'Keran air rusak',
            reporterName: 'Ibu Sari',
            category: 'FASILITAS',
            status: 'DIPROSES',
            hasPdf: false,
            createdAt: '2026-10-29T00:00:00.000Z'
          }]
        }), { status: 200, headers: { 'content-type': 'application/json' } });
      }
      return null;
    });

    const { container } = render(<DumasPage notify={vi.fn()} />);

    const rowTitle = await screen.findByText('Keran air rusak');
    const row = rowTitle.closest('tr');
    expect(row).toBeTruthy();
    const pill = within(row!).getByText('Diproses');
    expect(pill.closest('.siab2-status-pill')).toBeTruthy();

    const deleteButton = screen.getByRole('button', { name: /Hapus/i });
    expect(deleteButton.className).toContain('dumas-delete-btn');
    expect(deleteButton.querySelector('svg')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Simpan/i }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toMatch(/Nama pelapor wajib diisi/i);
    expect(fetchMock.mock.calls.some(([, init]) => String((init as RequestInit | undefined)?.method || 'GET').toUpperCase() === 'POST')).toBe(false);
    expect(container.querySelector('.inline-error')).toBeTruthy();
  });

  it('renders skip-link targeting #main-content on /siab2 landing page', () => {
    const { container } = render(<SIAB2PreviewLanding />);

    const skipLink = container.querySelector('a.skip-link');
    expect(skipLink).toBeTruthy();
    expect(skipLink?.getAttribute('href')).toBe('#main-content');
    const main = container.querySelector('main#main-content');
    expect(main).toBeTruthy();
  });

  it('renders student today status above filter actions while keeping select order [days, format, status]', async () => {
    stubEmptyFetch((url) => {
      if (url.includes('/students/me/today-status')) {
        return new Response(JSON.stringify({
          date: '2026-06-20',
          student: { id: 's1', fullName: 'Citra', className: 'X A' },
          summary: { completedCount: 2, pendingCount: 3, overallStatus: 'PERLU_DILENGKAPI' },
          items: [{ key: 'GATE_IN', label: 'Scan Datang', status: 'DONE', time: '07:00', description: 'Tercatat.' }],
          nextActions: ['Scan pulang sebelum keluar sekolah.']
        }), { status: 200, headers: { 'content-type': 'application/json' } });
      }
      return null;
    });

    const { container } = render(<MyAttendancePage student />);
    await screen.findByText('Scan Datang');

    const todayPanel = container.querySelector('.student-today-panel');
    const filterBlock = container.querySelector('.student-filter-actions');
    expect(todayPanel).toBeTruthy();
    expect(filterBlock).toBeTruthy();
    expect(Boolean(todayPanel && filterBlock && (todayPanel.compareDocumentPosition(filterBlock) & Node.DOCUMENT_POSITION_FOLLOWING))).toBe(true);

    const selects = screen.getAllByRole('combobox');
    expect(selects).toHaveLength(3);
    expect((selects[0] as HTMLSelectElement).value).toBe('60');
    expect((selects[1] as HTMLSelectElement).value).toBe('xlsx');
    expect((selects[2] as HTMLSelectElement).value).toBe('');
  });

  it('keeps PrincipalDashboard KPI grid with data-tour="principal-summary" and removes duplicate read-only hero prose', async () => {
    stubEmptyFetch((url) => {
      if (url.includes('/reports/dashboard')) {
        return new Response(JSON.stringify({
          staffPresentToday: 12,
          studentCompleteCount: 120,
          studentMissingDepartureCount: 5,
          unclosedSessions: 1,
          closedSessions: 8,
          openSessions: 1,
          sessionsToday: 10,
          prayerDhuhaToday: 100,
          prayerDzuhurToday: 95,
          gateTapCount: 240,
          openFlags: 2,
          attendanceCoveragePercent: 92
        }), { status: 200, headers: { 'content-type': 'application/json' } });
      }
      return null;
    });

    const { container } = render(<PrincipalDashboard />);
    expect(await screen.findByText('Kepala/Staf Hadir')).toBeInTheDocument();
    expect(container.querySelector('[data-tour="principal-summary"]')).toBeTruthy();
    expect(screen.queryByText('PANTAUAN READ-ONLY')).not.toBeInTheDocument();
  });

  it('guards coarse-pointer touch floor from inflating raw checkboxes and sizes .setting-check-row checkboxes to 24px', () => {
    expect(stylesCss).toMatch(/input:not\(\[type="checkbox"\]\):not\(\[type="radio"\]\),\s*select,\s*\[role="button"\]\s*\{\s*min-height:\s*44px;/);
    expect(stylesCss).not.toMatch(/input\[type="checkbox"\],\s*input\[type="radio"\]\s*\{\s*min-width:\s*44px;\s*min-height:\s*44px;/);
    const checkRowMatch = stylesCss.match(/\.setting-check-row\s*\{([^}]*)\}/);
    expect(checkRowMatch).toBeTruthy();
    expect(checkRowMatch![1]).toContain('display: flex');
    expect(checkRowMatch![1]).toContain('min-height: 44px');
    const checkInputMatch = stylesCss.match(/\.setting-check-row\s+input\[type="checkbox"\]\s*\{([^}]*)\}/);
    expect(checkInputMatch).toBeTruthy();
    expect(checkInputMatch![1]).toContain('width: 24px');
    expect(checkInputMatch![1]).toContain('height: 24px');
    expect(checkInputMatch![1]).toContain('flex-shrink: 0');
  });

  it('ensures collapsible StepGuide <summary> meets 44px touch target height and ToastHost sits below topbar', () => {
    const summaryMatch = stylesCss.match(/\.step-guide-collapsible\s*>\s*summary\.step-guide-title\s*\{([^}]*)\}/);
    expect(summaryMatch).toBeTruthy();
    expect(summaryMatch![1]).toContain('min-height: 44px');
    expect(summaryMatch![1]).toContain('display: flex');

    const toastHostMatch = stylesCss.match(/\.toast-host\s*\{([^}]*)\}/);
    expect(toastHostMatch).toBeTruthy();
    expect(toastHostMatch![1]).toContain('calc(var(--topbar-h, 64px) + 12px)');

    const { container } = render(<ToastHost toasts={[{ id: 1, type: 'ok', message: 'Pengajuan berhasil dikirim.' }]} onClose={vi.fn()} />);
    expect(container.querySelector('.toast-host')).toBeTruthy();
    expect(screen.getByText('Pengajuan berhasil dikirim.')).toBeInTheDocument();
  });
});
