package p;

class Captures {
    interface Intf {
        int get();
    }

    Intf make(final int prm1) {
        final int zzz = prm1 + 1;
        class InnClass implements Intf {
            int val$prm1 = prm1;
            int val$zzz = zzz;

            public int get() {
                return val$prm1 + val$zzz;
            }
        }
        return new InnClass();
    }
}
