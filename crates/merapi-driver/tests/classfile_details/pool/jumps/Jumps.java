package pool.jumps;

class Jumps {
    void a(java.util.Iterator<Runnable> it) {
        while (it.hasNext()) {
            Runnable r = it.next();
            try {
                r.run();
            } catch (RuntimeException e) {
                System.out.println(e);
            }
        }
    }
    int trim(int left, int right, int k, int max) {
        int threshold = 0;
        int iterations = 0;
        while (left < right) {
            int pivot = (left + right + 1) >>> 1;
            if (pivot > k) {
                right = pivot - 1;
            } else if (pivot < k) {
                left = Math.max(pivot, left + 1);
                threshold = pivot;
            } else {
                break;
            }
            iterations++;
            if (iterations >= max) {
                int[] sorted = new int[iterations];
                java.util.Arrays.sort(sorted);
                break;
            }
        }
        return threshold;
    }
    void close(java.util.Deque<String> open) {
        if (open != null
            && open.size() > 1) {
            while (true) {
                String s = open.peek();
                if (s.isEmpty()) {
                    open.pop();
                } else if (s.length() > 2) {
                    open.push("a");
                } else {
                    break;
                }
            }
        }
        open.clear();
    }
    int skip(java.io.InputStream in, int i) throws java.io.IOException {
        if (i < 0) {
            try {
                i = in.read();
            } catch (java.io.EOFException e) {
                return -1;
            }
        } else {
            in.mark(1);
        }
        while (true) {
            if (i > 32) {
                if (i == '/' || i == '#') {
                    return in.available();
                }
                return i;
            } else {
                if (i == 13 || i == 10) {
                    ++i;
                }
            }
            try {
                i = in.read();
            } catch (java.io.EOFException e) {
                return -2;
            }
        }
    }
    int uninterruptibly(java.util.concurrent.BlockingQueue<String> q, int n) {
        int added = 0;
        boolean interrupted = false;
        try {
            while (added < n) {
                if (added > 3) {
                    String e;
                    while (true) {
                        try {
                            e = q.take();
                            break;
                        } catch (InterruptedException ex) {
                            interrupted = true;
                        }
                    }
                    if (e == null) {
                        break;
                    }
                    added++;
                }
            }
        } finally {
            if (interrupted) {
                Thread.currentThread().interrupt();
            }
        }
        return added;
    }
    String find(Object[] names, String name) {
        for (int i = 0, len = names.length; i < len; ++i) {
            if (name.equals(names[i])) {
                Object t = names[i];
                if (t instanceof String) {
                    Object t2 = t.toString();
                    if (t2 != null) {
                        t = t2;
                    } else {
                    }
                }
                return t.toString();
            }
        }
        return null;
    }
    int nested(int n, String s) {
        outer:
        for (;;) {
            switch (n) {
                case 1:
                    int v = n * 2;
                    n = v;
                    break;
                case 2: {
                    if (s == null) {
                        continue outer;
                    }
                    break outer;
                }
                case 3:
                    switch (s) {
                        case "a":
                            n++;
                            break;
                        case "b":
                            return 4;
                        default:
                            n--;
                    }
                    break;
                default:
                    if (n > 9) {
                        n -= 3;
                    } else {
                        do {
                            if (n > 3) {
                                n--;
                                continue;
                            }
                            n++;
                        } while (n < 8 && s != null);
                    }
            }
        }
        synchronized (this) {
            if (n > 2) {
                n = n > 5 ? s.isEmpty() ? 1 : 2 : n;
            }
        }
        while (n > 0) {
            for (;;) {
                if (n > 4) break;
                if (n > 3) continue;
                n--;
            }
        }
        return n;
    }
    boolean bools(boolean a, boolean b, Object o) {
        boolean c = a ? b : !b && (a || o == null);
        while (!(a && b) || (c ? a : b)) {
            if (c) {
                if (b) {
                    a = false;
                } else {
                    continue;
                }
            }
            b = a == (c || !a);
        }
        return c;
    }
}
