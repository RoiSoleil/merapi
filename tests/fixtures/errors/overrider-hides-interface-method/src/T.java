import java.util.Collection;
import java.util.List;

class T {
  interface Terms {
    interface Bucket {}

    List<? extends Bucket> getBuckets();
  }

  abstract static class InternalTerms<X, B extends InternalTerms.IBucket<B>> implements Terms {
    abstract static class IBucket<B extends IBucket<B>> implements Terms.Bucket {}

    public abstract List<B> getBuckets();
  }

  static final class S extends InternalTerms.IBucket<S> {}

  void parameterized(InternalTerms<String, S> terms, Terms plain) {
    Collection<Terms.Bucket> a = terms.getBuckets();
    Collection<Terms.Bucket> b = plain.getBuckets();
    Collection<S> c = terms.getBuckets();
  }
}
