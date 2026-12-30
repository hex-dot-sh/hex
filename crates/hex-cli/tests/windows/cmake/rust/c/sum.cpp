#include <numeric>
#include <vector>

extern "C" int square(int n);

extern "C" int sum_of_squares(int count) {
  std::vector<int> all;
  for (int i = 1; i <= count; i++) all.push_back(square(i));
  return std::accumulate(all.begin(), all.end(), 0);
}
