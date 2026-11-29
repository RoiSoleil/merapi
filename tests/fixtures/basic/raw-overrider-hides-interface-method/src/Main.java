import java.util.ArrayList;
import java.util.Collection;
import java.util.List;

public class Main {
  interface Terms {
    interface Bucket {
      String key();
    }

    List<? extends Bucket> getBuckets();
  }

  abstract static class InternalTerms<X, B extends InternalTerms.IBucket<B>> implements Terms {
    abstract static class IBucket<B extends IBucket<B>> implements Terms.Bucket {}

    public abstract List<B> getBuckets();
  }

  static final class StringBucket extends InternalTerms.IBucket<StringBucket> {
    final String key;

    StringBucket(String key) {
      this.key = key;
    }

    public String key() {
      return key;
    }
  }

  static final class StringTerms extends InternalTerms<String, StringBucket> {
    public List<StringBucket> getBuckets() {
      List<StringBucket> l = new ArrayList<>();
      l.add(new StringBucket("a"));
      l.add(new StringBucket("b"));
      return l;
    }
  }

  @SuppressWarnings("unchecked")
  static int count(InternalTerms terms) {
    Collection<Terms.Bucket> buckets = terms.getBuckets();
    int n = 0;
    for (Terms.Bucket b : buckets) {
      n += b.key().length();
    }
    return n + buckets.size();
  }

  public static void main(String[] args) {
    System.out.println(count(new StringTerms()));
  }
}
