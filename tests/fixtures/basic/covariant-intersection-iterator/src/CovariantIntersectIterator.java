import java.io.Serializable;
import java.util.Iterator;

public class CovariantIntersectIterator {

    public static void main(String... args) {
        int npeCount = 0;
        try {
            for (Object s : (MyIterable & Serializable) null) {}
        } catch (NullPointerException e) {
            npeCount++;
        }
        try {
            for (Object s : (MyIterableBase & Iterable<Object>) null) {}
        } catch (NullPointerException e) {
            npeCount++;
        }
        if (npeCount != 2) {
            throw new AssertionError("Expected NPE missing");
        }
    }

    abstract static class MyIterableBase {
        public abstract MyIterable.MyIterator iterator();
    }

    static class MyIterable extends MyIterableBase implements Iterable<Object> {

        class MyIterator implements Iterator<Object> {

            public boolean hasNext() {
                return false;
            }

            public Object next() {
                return null;
            }

            public void remove() {}
        }

        public MyIterator iterator() {
            return new MyIterator();
        }
    }
}
