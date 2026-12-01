package p;

import java.util.ArrayList;
import java.util.List;

public class Wavelet {
    private class Node {
        Node left;
        List<Integer> counts = new ArrayList<>();

        Node(int[] arr, int low, int high) {
            if (low == high) {
                return;
            }
            int mid = low + (high - low) / 2;
            List<Integer> leftArr = new ArrayList<>();
            for (int x : arr) {
                if (x <= mid) {
                    leftArr.add(x);
                    counts.add(x);
                }
            }
            if (!leftArr.isEmpty()) {
                this.left = new Node(leftArr.stream().mapToInt(i -> i).toArray(), low, mid);
            }
        }
    }

    private final Node root;

    public Wavelet(int[] arr) {
        root = new Node(arr, 0, 10);
    }

    public Wavelet(int[] arr, int low, int high) {
        root = new Node(arr, low, high);
    }

    public static class Passed {
        class Inner {
            Inner(Object a, int depth) {
                if (depth > 0) {
                    new Inner(a, depth - 1);
                } else {
                    ((Passed) a).foo();
                }
            }
        }

        class Quiet {
            Quiet(int[] values, int depth) {
                for (int v : values) {
                    System.out.println(v);
                }
                if (depth > 0) {
                    new Quiet(values, depth - 1);
                }
            }
        }

        class Delegating {
            Delegating(Object o) {
                this(null, o);
            }

            Delegating(Object a, Object b) {
                ((Passed) a).foo();
            }
        }

        public Passed() {
            new Inner(this, 2);
            new Inner(null, 2);
            new Quiet(new int[] {1}, 2);
            new Delegating(this);
        }

        public void foo() {
        }
    }
}
